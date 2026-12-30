//! The derived-artifact database: "compute once" for everything a document's tasks need.
//!
//! An [`Artifact`] is a pure function of the document (and of other artifacts). A
//! [`DocumentContext`] holds one lazily-filled slot per registered artifact; `context.get::<A>()`
//! computes `A` on first use and returns the cached value afterwards. Tasks never call parsers
//! directly — they ask for artifacts — so tasks can share the same parsed document.
//!
//! A [`Facet`] is a question plugins can answer (a TypeScript view, say). Each provider declares
//! which documents it handles. `context.facet::<F>()` runs the matching provider once and caches
//! the answer. A task written against a facet does not need to name a plugin's artifacts.
//!
//! Facts about files outside the document, such as its project's `package.json`, are not the
//! document's: [`DocumentContext::files`] reads them from the registry's [`FileFacts`], which every
//! document of a run shares.
//!
//! A `DocumentContext` belongs to one worker thread for the lifetime of one document (it is
//! deliberately `!Sync`); parallelism is across documents. Asking for an artifact while it is being
//! computed (a dependency cycle) panics.

use std::any::{Any, TypeId as TypeIdentifier};
use std::cell::OnceCell;
#[cfg(feature = "trace-artifacts")]
use std::cell::RefCell;

use rustc_hash::FxHashMap;

use crate::computation::file_facts::FileFacts;
use crate::performance::{buffer_pool, measurement};
use crate::source::document::Document;
use crate::source::positions::{LineBreaks, LineIndex};

pub trait Artifact: 'static {
    type Output: 'static;
    /// Also the metrics phase name.
    const NAME: &'static str;
    fn compute(context: &DocumentContext<'_>) -> Self::Output;
}

pub trait Facet: 'static {
    type Output: 'static;
    /// Also the metrics phase name.
    const NAME: &'static str;
}

#[cfg(feature = "trace-artifacts")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtifactAccess {
    pub name: &'static str,
    pub cached: bool,
}

/// How a plugin answers a facet; boxed as `dyn Any` inside [`FacetEntry`].
type Provider<F> = Box<dyn Fn(&DocumentContext<'_>) -> <F as Facet>::Output + Send + Sync>;

struct FacetEntry {
    slot: usize,
    providers: Vec<FacetProvider>,
}

struct FacetProvider {
    identifier: &'static str,
    applies: Box<dyn Fn(&Document) -> bool + Send + Sync>,
    compute: Box<dyn Any + Send + Sync>,
    is_fallback: bool,
}

#[derive(Default)]
pub struct ArtifactRegistry {
    index: FxHashMap<TypeIdentifier, usize>,
    names: Vec<&'static str>,
    /// `{:#?}` of each slot's value, by slot; `None` for a facet.
    views: Vec<Option<View>>,
    facets: FxHashMap<TypeIdentifier, FacetEntry>,
    files: FileFacts,
}

type View = fn(&dyn Any, &mut dyn std::fmt::Write) -> std::fmt::Result;

fn view<A: Artifact>(value: &dyn Any, out: &mut dyn std::fmt::Write) -> std::fmt::Result
where
    A::Output: std::fmt::Debug,
{
    let value: &A::Output = value
        .downcast_ref()
        .expect("artifact slot holds its own output type");
    write!(out, "{value:#?}")
}

impl std::fmt::Debug for ArtifactRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArtifactRegistry")
            .field("names", &self.names)
            .finish_non_exhaustive()
    }
}

impl ArtifactRegistry {
    /// # Panics
    ///
    /// If another artifact or facet uses `A::NAME`.
    pub(crate) fn register<A: Artifact>(&mut self)
    where
        A::Output: std::fmt::Debug,
    {
        let next = self.names.len();
        if let std::collections::hash_map::Entry::Vacant(e) =
            self.index.entry(TypeIdentifier::of::<A>())
        {
            assert!(
                !self.names.contains(&A::NAME),
                "artifact or facet name `{}` is registered twice",
                A::NAME
            );
            e.insert(next);
            self.names.push(A::NAME);
            self.views.push(Some(view::<A>));
        }
    }

    /// Registers a provider and its document predicate for facet `F`.
    ///
    /// # Panics
    ///
    /// If `identifier` already provides `F`.
    pub(crate) fn provide<F: Facet>(
        &mut self,
        identifier: &'static str,
        applies: impl Fn(&Document) -> bool + Send + Sync + 'static,
        provider: impl Fn(&DocumentContext<'_>) -> F::Output + Send + Sync + 'static,
    ) {
        let next = self.names.len();
        let entry = self
            .facets
            .entry(TypeIdentifier::of::<F>())
            .or_insert_with(|| {
                assert!(
                    !self.names.contains(&F::NAME),
                    "artifact or facet name `{}` is registered twice",
                    F::NAME
                );
                FacetEntry {
                    slot: next,
                    providers: Vec::new(),
                }
            });
        if entry.slot == next {
            self.names.push(F::NAME);
            self.views.push(None);
        }
        assert!(
            entry.providers.iter().all(|p| p.identifier != identifier),
            "{identifier} provides facet `{}` twice",
            F::NAME
        );
        let provider: Provider<F> = Box::new(provider);
        entry.providers.push(FacetProvider {
            identifier,
            applies: Box::new(applies),
            compute: Box::new(provider),
            is_fallback: false,
        });
    }

    /// Registers a provider that answers for a document no [`Self::provide`] handles. Plugins that
    /// find `F` the same way share one, by its `identifier`.
    pub(crate) fn provide_fallback<F: Facet>(
        &mut self,
        identifier: &'static str,
        applies: impl Fn(&Document) -> bool + Send + Sync + 'static,
        provider: impl Fn(&DocumentContext<'_>) -> F::Output + Send + Sync + 'static,
    ) {
        let is_answered = (self.facets.get(&TypeIdentifier::of::<F>()))
            .is_some_and(|entry| entry.providers.iter().any(|p| p.identifier == identifier));
        if is_answered {
            return;
        }
        self.provide::<F>(identifier, applies, provider);
        let entry = self.facets.get_mut(&TypeIdentifier::of::<F>());
        let provider = entry.and_then(|entry| entry.providers.last_mut());
        provider.expect("just provided").is_fallback = true;
    }

    /// Whether a provider handles `document` for facet `F`.
    #[must_use]
    pub fn provides<F: Facet>(&self, document: &Document) -> bool {
        self.facets
            .get(&TypeIdentifier::of::<F>())
            .is_some_and(|e| e.providers.iter().any(|p| (p.applies)(document)))
    }

    /// The facts about files that the registry's documents share. A long-running host invalidates
    /// a path here when it changes.
    #[must_use]
    pub const fn files(&self) -> &FileFacts {
        &self.files
    }

    #[must_use]
    pub fn names(&self) -> &[&'static str] {
        &self.names
    }

    fn slot<A: Artifact>(&self) -> usize {
        *self
            .index
            .get(&TypeIdentifier::of::<A>())
            .unwrap_or_else(|| panic!("artifact `{}` is not registered", A::NAME))
    }
}

#[derive(Debug)]
pub struct DocumentContext<'a> {
    pub document: &'a Document,
    registry: &'a ArtifactRegistry,
    slots: Vec<OnceCell<Box<dyn Any>>>,
    /// One per [`LineBreaks`], in its order.
    line_indexes: [OnceCell<LineIndex>; 3],
    #[cfg(feature = "trace-artifacts")]
    computed: RefCell<Vec<&'static str>>,
    #[cfg(feature = "trace-artifacts")]
    accesses: RefCell<Vec<ArtifactAccess>>,
}

struct SlotBuffers;

impl<'a> DocumentContext<'a> {
    #[must_use]
    pub fn new(document: &'a Document, registry: &'a ArtifactRegistry) -> Self {
        let mut slots = buffer_pool::take_keyed::<SlotBuffers, _>();
        slots.resize_with(registry.names.len(), OnceCell::new);
        DocumentContext {
            document,
            registry,
            slots,
            line_indexes: [OnceCell::new(), OnceCell::new(), OnceCell::new()],
            #[cfg(feature = "trace-artifacts")]
            computed: RefCell::default(),
            #[cfg(feature = "trace-artifacts")]
            accesses: RefCell::default(),
        }
    }

    #[inline]
    pub fn source_text(&self) -> &'a str {
        &self.document.text
    }

    /// # Panics
    ///
    /// If `A` was not registered in this context's registry.
    pub fn get<A: Artifact>(&self) -> &A::Output {
        let slot = &self.slots[self.registry.slot::<A>()];
        #[cfg(feature = "trace-artifacts")]
        self.accesses.borrow_mut().push(ArtifactAccess {
            name: A::NAME,
            cached: slot.get().is_some(),
        });
        slot.get_or_init(|| {
            let _p = measurement::phase(A::NAME);
            #[cfg(feature = "trace-artifacts")]
            self.computed.borrow_mut().push(A::NAME);
            Box::new(A::compute(self))
        })
        .downcast_ref()
        .expect("artifact slot holds its own output type")
    }

    /// `None` when no provider handles this document.
    ///
    /// # Panics
    ///
    /// If more than one provider handles this document for `F`.
    pub fn facet<F: Facet>(&self) -> Option<&F::Output> {
        let entry = self.registry.facets.get(&TypeIdentifier::of::<F>())?;
        let matching = |is_fallback| {
            (entry.providers.iter())
                .filter(move |p| p.is_fallback == is_fallback && (p.applies)(self.document))
        };
        let mut fallbacks = matching(true);
        let mut matching = matching(false);
        let provider = match matching.next() {
            Some(provider) => provider,
            None => fallbacks.next()?,
        };
        assert!(
            matching.next().is_none(),
            "multiple providers handle facet `{}` for `{}`",
            F::NAME,
            self.document.path
        );
        Some(self.answer::<F>(entry.slot, provider.compute.as_ref()))
    }

    fn answer<F: Facet>(&self, slot: usize, provider: &(dyn Any + Send + Sync)) -> &F::Output {
        #[cfg(feature = "trace-artifacts")]
        self.accesses.borrow_mut().push(ArtifactAccess {
            name: F::NAME,
            cached: self.slots[slot].get().is_some(),
        });
        self.slots[slot]
            .get_or_init(|| {
                let _p = measurement::phase(F::NAME);
                #[cfg(feature = "trace-artifacts")]
                self.computed.borrow_mut().push(F::NAME);
                let provider = provider
                    .downcast_ref::<Provider<F>>()
                    .expect("a facet entry holds its own provider type");
                Box::new(provider(self))
            })
            .downcast_ref()
            .expect("facet slot holds its own output type")
    }

    /// The facts about files outside the document, shared with the run's other documents.
    #[must_use]
    pub const fn files(&self) -> &'a FileFacts {
        &self.registry.files
    }

    /// The document's lines, ended as `breaks` ends them; built once per convention.
    pub fn lines(&self, breaks: LineBreaks) -> &LineIndex {
        let slot = match breaks {
            LineBreaks::Newline => 0,
            LineBreaks::Ecmascript => 1,
            LineBreaks::LanguageServer => 2,
        };
        self.line_indexes[slot].get_or_init(|| LineIndex::with_breaks(self.source_text(), breaks))
    }

    /// Writes `{:#?}` of artifact `name` when this context has computed it, for a host that shows
    /// what tasks computed; `None` when it has not, or `name` is a facet.
    pub fn view(&self, name: &str, out: &mut dyn std::fmt::Write) -> Option<std::fmt::Result> {
        let slot = self.registry.names.iter().position(|n| *n == name)?;
        let view = self.registry.views[slot]?;
        let value = self.slots[slot].get()?;
        Some(view(value.as_ref(), out))
    }

    /// Artifacts computed so far in this context, in order (for tests and tracing).
    #[cfg(feature = "trace-artifacts")]
    pub fn computed(&self) -> Vec<&'static str> {
        self.computed.borrow().clone()
    }

    #[cfg(feature = "trace-artifacts")]
    pub fn accesses(&self) -> Vec<ArtifactAccess> {
        self.accesses.borrow().clone()
    }
}

impl Drop for DocumentContext<'_> {
    fn drop(&mut self) {
        buffer_pool::give_keyed::<SlotBuffers, _>(std::mem::take(&mut self.slots));
    }
}

#[cfg(test)]
mod tests;
