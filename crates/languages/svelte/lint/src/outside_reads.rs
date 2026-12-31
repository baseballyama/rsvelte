//! The reads of a script's names that a linter of the script alone does not see.

use oxc_semantic::SymbolId;
use oxc_span::GetSpan;
use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_typescript_semantic::globals::Declared;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::rule::File;
use crate::rules::shared::svelte_names::TopLevelNames;
use crate::rules::shared::virtual_reads::virtually_read;

#[cfg(test)]
mod tests;

/// Those of `writes` whose variable is also read outside the script that has the write: in the
/// markup, in the other script, as a store, or by the parent of a `$bindable()` prop.
///
/// A write is the offset of the name it assigns. The order of the reads and the write does not
/// matter, because the markup reads a name again whenever it changes.
#[must_use]
pub fn read_outside_script(context: &DocumentContext<'_>, writes: &[u32]) -> FxHashSet<u32> {
    let globals = Declared::default();
    let Ok(file) = File::new(context, &globals) else {
        return FxHashSet::default();
    };
    let (Some(component), Some(resolution), Some(top_level)) = (
        file.component(),
        file.resolution(),
        TopLevelNames::new(&file),
    ) else {
        return FxHashSet::default();
    };
    let scoping = resolution.scoping();
    let runes = file.runes() != Some(false);
    let mut read = FxHashSet::default();
    virtually_read(&file, runes, &mut read);
    for name in scoping.root_unresolved_references().keys() {
        read.extend(top_level.stores(name.as_str(), runes));
    }
    let script_of = |at: u32| {
        component.scripts().position(|script| {
            (script.content.start_offset..script.content.end_offset).contains(&at)
        })
    };
    // One answer for all writes of a variable in a script, which may be many.
    let mut answers: FxHashMap<(SymbolId, Option<usize>), bool> = FxHashMap::default();
    written_symbols(&file, writes)
        .into_iter()
        .filter(|&(write, symbol)| {
            let script = script_of(write);
            *answers.entry((symbol, script)).or_insert_with(|| {
                read.contains(&symbol)
                    || scoping
                        .get_resolved_reference_ids(symbol)
                        .iter()
                        .any(|&reference| {
                            scoping.get_reference(reference).is_read()
                                && script_of(resolution.reference_span(reference).start) != script
                        })
            })
        })
        .map(|(write, _)| write)
        .collect()
}

/// The variable each of `writes` declares or assigns.
fn written_symbols(file: &File<'_>, writes: &[u32]) -> FxHashMap<u32, SymbolId> {
    let writes: FxHashSet<u32> = writes.iter().copied().collect();
    let scoping = file.semantic().scoping();
    let mut symbols = FxHashMap::default();
    for symbol in scoping.symbol_ids() {
        let declared = scoping.symbol_span(symbol).start;
        let assigned = scoping
            .get_resolved_references(symbol)
            .filter(|reference| reference.is_write())
            .map(|reference| file.nodes().kind(reference.node_id()).span().start);
        for at in std::iter::once(declared).chain(assigned) {
            if writes.contains(&at) {
                symbols.insert(at, symbol);
            }
        }
    }
    symbols
}
