//! oxc's serializer, writing through [`Writer`] with acorn's names and fields.

use oxc_data_structures::code_buffer::CodeBuffer;
use oxc_estree::{
    CompactFormatter, ConfigNoFixes, ESTree, ESTreeSpan, SequenceSerializer, Serializer,
    StructSerializer,
};

use super::Writer;
use super::splice::Hoisted;

impl<'s, 'w> Serializer for &'s mut Writer<'w> {
    type Formatter = CompactFormatter;
    type SequenceSerializer = List<'s, 'w>;
    type StructSerializer = Node<'s, 'w>;

    fn include_ts_fields(&self) -> bool {
        self.typescript
    }

    fn ranges(&self) -> bool {
        false
    }

    fn serialize_struct(self) -> Node<'s, 'w> {
        let at = self.out.len();
        self.out.object();
        Node {
            writer: self,
            kind: "",
            tail: false,
            unread: false,
            typed: false,
            index: None,
            at,
            type_parameters: None,
            hoisted: Hoisting::Off,
        }
    }

    fn serialize_sequence(self) -> List<'s, 'w> {
        self.out.array();
        let key = self.slot.0;
        List {
            writer: self,
            elements: 0,
            key,
        }
    }

    fn record_fix_path(&mut self) {}

    fn buffer_mut(&mut self) -> &mut CodeBuffer {
        self.out.staging_mut()
    }

    fn buffer_and_formatter_mut(&mut self) -> (&mut CodeBuffer, &mut CompactFormatter) {
        (self.out.staging_mut(), &mut self.formatter)
    }
}

/// One node, or another object, as oxc writes it.
pub(in crate::parse) struct Node<'s, 'w> {
    writer: &'s mut Writer<'w>,
    /// The node's `type`, as acorn names it; empty before the field.
    kind: &'static str,
    /// A `TemplateElement`'s `tail`, which decides its span.
    tail: bool,
    /// An identifier without a name: an expression the loose parser could not read, which
    /// upstream gives no `loc`.
    unread: bool,
    /// Type arguments were written, after which acorn-typescript leaves a call's `optional` out.
    typed: bool,
    /// Its order among the part's nodes; absent for an object that is not a node.
    index: Option<u32>,
    /// Where its object's token is.
    at: usize,
    /// The span of its type parameters, in bytes, when it has them.
    type_parameters: Option<[u32; 2]>,
    hoisted: Hoisting,
}

/// A class method's function, whose type parameters acorn-typescript gives the method.
enum Hoisting {
    Off,
    /// It is one, and has written no type parameters yet.
    Wanted,
    /// The type parameters taken out of it for its method.
    Taken(Hoisted),
}

impl StructSerializer for Node<'_, '_> {
    type Config = ConfigNoFixes;
    type Formatter = CompactFormatter;

    fn serialize_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) {
        let writer = &mut *self.writer;
        if key == "type" {
            value.serialize(&mut *writer);
            let (kind, modifiers) = writer.types.acorn(writer.out.staged());
            self.kind = kind;
            writer.out.discard_staged();
            self.index = Some(writer.seen);
            if std::mem::take(&mut writer.hoist) {
                self.hoisted = Hoisting::Wanted;
            }
            writer.seen += 1;
            if let Some(shape) = &mut writer.shape {
                shape.open(self.kind, writer.slot.0, writer.slot.1);
                writer.opened(self.at);
            }
            writer.key("type").kind(self.kind);
            for &modifier in modifiers {
                writer.key(modifier).boolean(true);
            }
            return;
        }
        writer.slot = (key, None);
        if key == "optional" && self.typed || (self.kind, key) == ("TSModuleDeclaration", "kind") {
            return;
        }
        if key == "tail" && self.kind == "TemplateElement" {
            value.serialize(&mut *writer);
            self.tail = writer.out.staged() == "true";
        } else if key == "name" && self.kind == "Identifier" {
            value.serialize(&mut *writer);
            self.unread = writer.out.staged() == "\"\"";
        }
        if !writer.out.staged().is_empty() {
            writer.key(key);
            writer.out.settle();
            return;
        }
        if (self.kind, key) == ("TSTypeParameter", "name") {
            // acorn-typescript names a type parameter with a string.
            let (mark, first) = (writer.mark(), writer.seen);
            writer.serialized(value);
            writer.keep_field(mark, first, "name");
            writer.key(key);
            return;
        }
        if key == "value" && matches!(self.kind, "MethodDefinition" | "TSAbstractMethodDefinition")
        {
            writer.key(key);
            writer.hoist = true;
            writer.serialized(value);
            if let Some(hoisted) = writer.hoisted.take() {
                writer.key("typeParameters");
                writer.paste(&hoisted, self.index);
            }
            return;
        }
        if absent_when_empty(self.kind, key, writer.typescript) {
            let (mark, first) = (writer.mark(), writer.seen);
            writer.serialized(value);
            if writer.out.empty_since(mark) {
                writer.out.truncate(mark);
                return;
            }
            if key == "typeParameters"
                && matches!(self.kind, "FunctionExpression" | "TSDeclareMethod")
            {
                self.type_parameters = Some(writer.type_parameters);
                if matches!(self.hoisted, Hoisting::Wanted) {
                    self.hoisted = Hoisting::Taken(writer.hoisted_since(mark, first));
                    return;
                }
            }
            if key == "typeArguments" {
                self.typed = true;
            }
            if self.kind == "ImportExpression" && key == "options" {
                // acorn-typescript keeps `import()`'s second argument in a list.
                writer.wrap_since(mark, first);
                writer.key("arguments");
            } else {
                writer.key(acorn_key(self.kind, key));
            }
            return;
        }
        writer.key(acorn_key(self.kind, key));
        writer.serialized(value);
    }

    fn serialize_js_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) {
        if !self.writer.typescript {
            self.serialize_field(key, value);
        }
    }

    fn serialize_ts_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) {
        if self.writer.typescript {
            self.serialize_field(key, value);
        }
    }

    fn serialize_span<S: ESTreeSpan>(&mut self, span: S) {
        let [mut start, mut end] = span.range();
        if self.kind == "TemplateElement" && self.writer.typescript {
            // oxc widens it over the delimiters for TypeScript ESLint; acorn does not.
            start += 1;
            end -= if self.tail { 1 } else { 2 };
        }
        if self.kind == "TSTypeParameterDeclaration" {
            self.writer.type_parameters = [start, end];
        }
        // A method's function starts at its type parameters in oxc's tree and at its parameters
        // in acorn's.
        if let Some([parameters_start, parameters_end]) = self.type_parameters
            && start == parameters_start
        {
            start = self.writer.next_token_start(parameters_end);
        }
        if let Some(shape) = &mut self.writer.shape {
            match self.writer.program {
                // acorn's program starts at the start of the text it reads.
                Some(program) if self.kind == "Program" => shape.span(0, program.content_end),
                _ => shape.span(start, end),
            }
        }
        if self.kind == "Program"
            && let Some(program) = self.writer.program.take()
        {
            self.writer.program_position(program);
            return;
        }
        match self.writer.pattern_end {
            Some(pattern_end) if self.index == Some(0) => {
                (self.writer).stretched_position(start, (end, pattern_end), true);
            }
            Some(pattern_end) if self.kind == "TSTypeAnnotation" && start == pattern_end => {
                self.writer.position(start, end, false);
            }
            _ => self.writer.position(start, end, !self.unread),
        }
    }

    fn end(self) {
        if let Hoisting::Taken(hoisted) = self.hoisted {
            self.writer.hoisted = Some(hoisted);
        }
        let shaped = self.index.filter(|_| self.writer.shape.is_some());
        if let Some(index) = shaped {
            if let Some(shape) = &mut self.writer.shape {
                shape.close();
            }
            self.writer.closed(index);
        }
        // With its shape, the program gets the comment after the part.
        if self.index.is_some()
            && shaped.is_none()
            && self.kind == "Program"
            && !self.writer.program_comments.is_empty()
        {
            let comments = std::mem::take(&mut self.writer.program_comments);
            self.writer.program_comments(&comments);
        }
        self.writer.end();
        if let Some(index) = shaped {
            self.writer.ended(index);
        }
    }

    fn include_ts_fields(&self) -> bool {
        self.writer.typescript
    }

    fn ranges(&self) -> bool {
        false
    }
}

pub(in crate::parse) struct List<'s, 'w> {
    writer: &'s mut Writer<'w>,
    elements: u32,
    /// The field it is the value of.
    key: &'static str,
}

impl SequenceSerializer for List<'_, '_> {
    fn serialize_element<T: ESTree + ?Sized>(&mut self, value: &T) {
        self.writer.slot = (self.key, Some(self.elements));
        self.elements += 1;
        self.writer.serialized(value);
    }

    fn end(self) {
        if let Some(shape) = &mut self.writer.shape {
            shape.list(self.key, self.elements);
        }
        self.writer.end();
    }
}

/// The `type`s of the nodes written, by the JSON text oxc writes of each, one slot each: there
/// are a few hundred, and every node asks.
pub(in crate::parse) struct Types([(&'static str, Acorn); TYPES]);

/// acorn's name of a type, and the modifiers acorn-typescript writes as fields instead.
type Acorn = (&'static str, &'static [&'static str]);

const TYPES: usize = 64;

impl Types {
    pub(in crate::parse) const fn new() -> Self {
        Self([("", ("", &[])); TYPES])
    }

    /// acorn's name of the type oxc writes as `json`, and the modifiers it stands for.
    fn acorn(&mut self, json: &str) -> Acorn {
        let bytes = json.as_bytes();
        let at = |index: usize| usize::from(bytes.get(index).copied().unwrap_or(0));
        let slot = (bytes.len() ^ (at(1) << 2) ^ (at(bytes.len().wrapping_sub(2)) << 4)) % TYPES;
        let (written, name) = self.0[slot];
        if written == json {
            return name;
        }
        let oxc = json.trim_matches('"');
        let name = acorn_type(oxc).unwrap_or_else(|| (leak(oxc), &[]));
        self.0[slot] = (leak(json), name);
        name
    }
}

/// A `type` oxc writes, kept for the life of the program: there are a few hundred of them. Each
/// thread looks it up in its own copy first, as every node asks.
fn leak(oxc: &str) -> &'static str {
    use std::cell::RefCell;
    use std::sync::{LazyLock, Mutex};
    type Names = rustc_hash::FxHashSet<&'static str>;
    static NAMES: LazyLock<Mutex<Names>> = LazyLock::new(Mutex::default);
    thread_local! {
        static SEEN: RefCell<Names> = RefCell::default();
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some(name) = seen.get(oxc) {
            return *name;
        }
        let name = intern(
            &mut NAMES
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            oxc,
        );
        seen.insert(name);
        name
    })
}

fn intern(names: &mut rustc_hash::FxHashSet<&'static str>, name: &str) -> &'static str {
    names.get(name).copied().unwrap_or_else(|| {
        let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
        names.insert(leaked);
        leaked
    })
}

/// The `type` acorn-typescript gives the node oxc calls `oxc`, where the two differ, with the
/// modifiers it writes as fields where oxc's type names them.
fn acorn_type(oxc: &str) -> Option<Acorn> {
    Some(match oxc {
        "TSInterfaceHeritage" | "TSClassImplements" => ("TSExpressionWithTypeArguments", &[]),
        "TSEmptyBodyFunctionExpression" => ("TSDeclareMethod", &[]),
        "TSAbstractMethodDefinition" => ("MethodDefinition", &["abstract"]),
        "TSAbstractPropertyDefinition" => ("PropertyDefinition", &["abstract"]),
        "AccessorProperty" => ("PropertyDefinition", &["accessor"]),
        "TSAbstractAccessorProperty" => ("PropertyDefinition", &["abstract", "accessor"]),
        _ => return None,
    })
}

/// acorn-typescript's name of the field oxc calls `key` on a node of `kind`.
fn acorn_key(kind: &str, key: &'static str) -> &'static str {
    match (kind, key) {
        (
            "TSFunctionType"
            | "TSConstructorType"
            | "TSMethodSignature"
            | "TSCallSignatureDeclaration"
            | "TSConstructSignatureDeclaration",
            "params",
        ) => "parameters",
        (
            "TSFunctionType"
            | "TSConstructorType"
            | "TSMethodSignature"
            | "TSCallSignatureDeclaration"
            | "TSConstructSignatureDeclaration",
            "returnType",
        ) => "typeAnnotation",
        ("TSExpressionWithTypeArguments", "typeArguments") => "typeParameters",
        ("TSImportType", "source") => "argument",
        ("ClassDeclaration" | "ClassExpression", "superTypeArguments") => "superTypeParameters",
        _ => key,
    }
}

/// Whether acorn-typescript leaves out a field that oxc writes as `null`, `false` or `[]`.
fn absent_when_empty(kind: &str, key: &str, typescript: bool) -> bool {
    match key {
        // Plain acorn writes them empty; acorn-typescript leaves them out.
        "attributes" | "options" => typescript,
        "optional" => !matches!(kind, "CallExpression" | "MemberExpression"),
        "decorators" | "typeAnnotation" | "typeArguments" | "typeParameters" | "returnType"
        | "declare" | "definite" | "accessibility" | "override" | "phase" | "hashbang"
        | "directive" | "superTypeArguments" | "implements" | "qualifier" => true,
        "readonly" => kind != "TSMappedType",
        "static" => matches!(
            kind,
            "TSPropertySignature" | "TSIndexSignature" | "TSMethodSignature"
        ),
        "abstract" => matches!(kind, "ClassDeclaration" | "ClassExpression"),
        "in" | "out" | "const" | "default" | "constraint" => kind == "TSTypeParameter",
        "global" => kind == "TSModuleDeclaration",
        "value" => kind == "RestElement",
        "extends" => kind == "TSInterfaceDeclaration",
        "body" => matches!(kind, "TSDeclareFunction" | "TSDeclareMethod"),
        _ => false,
    }
}
