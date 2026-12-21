//! Explicit linking of annotated component constructors.

use super::{Definition, External, Program};
use super::{native::NativeDefinition, program::LinkComponent};
use crate::{Error, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;

struct LinkContext {
    ids: BTreeMap<&'static str, usize>,
    handles: Vec<super::build::AffineUN>,
    missing: Option<&'static str>,
}

thread_local! {
    static LINK_CONTEXT: RefCell<Option<LinkContext>> = const { RefCell::new(None) };
}

struct RegistryScope(Option<LinkContext>);

impl RegistryScope {
    fn enter(ids: BTreeMap<&'static str, usize>) -> Self {
        Self(LINK_CONTEXT.with(|current| current.replace(Some(LinkContext { ids, handles: Vec::new(), missing: None }))))
    }
}

impl Drop for RegistryScope {
    fn drop(&mut self) {
        LINK_CONTEXT.with(|current| current.replace(self.0.take()));
    }
}

/// Constructs a constant circuit word in the registry selected for lowering.
#[doc(hidden)]
pub fn component_word<W: super::typed::ComponentWord>(symbol: &'static str) -> W {
    W::constant_component_id(linked_component_id(symbol))
}

#[doc(hidden)]
pub fn linked_component_id(symbol: &'static str) -> usize {
    LINK_CONTEXT.with(|context| {
        let mut context = context.borrow_mut();
        let context = context.as_mut().expect("component ID lookup requires a linked registry");
        if let Some(&id) = context.ids.get(symbol) {
            id
        } else {
            // Allow this constructor to finish so the linker can return a diagnostic.
            context.missing.get_or_insert(symbol);
            0
        }
    })
}

#[derive(Clone, Copy)]
pub struct ComponentId(&'static str);

impl From<&'static str> for ComponentId {
    fn from(name: &'static str) -> Self {
        Self::new(name)
    }
}

impl ComponentId {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    const fn same(self, other: Self) -> bool {
        let a = self.0.as_bytes();
        let b = other.0.as_bytes();
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct RegisteredComponent {
    id: ComponentId,
    symbol: &'static str,
    pinned: Option<usize>,
}

/// A component constructor can lower DSL operations or supply a prebuilt relation.
pub enum ComponentDefinition<C> {
    Build {
        inputs: fn(&super::build::Builder<'_, C>) -> Vec<usize>,
        build: fn(&mut super::build::Builder<'_, C>),
    },
    Dsl(Definition),
    Native(NativeDefinition),
}

impl<C> From<Definition> for ComponentDefinition<C> {
    fn from(value: Definition) -> Self {
        Self::Dsl(value)
    }
}

impl<C> From<NativeDefinition> for ComponentDefinition<C> {
    fn from(value: NativeDefinition) -> Self {
        Self::Native(value)
    }
}

impl RegisteredComponent {
    pub const fn new(id: ComponentId, symbol: &'static str, pinned: Option<usize>) -> Self {
        Self { id, symbol, pinned }
    }
}

/// Implemented by `#[component]` for configurations satisfying the component's bounds.
/// Metadata queries work without a configuration. Only construction needs the capability.
///
/// ```compile_fail,E0277
/// use rcs::dsl::build::{Builder, component, component_registry, literal_id};
/// trait Memory { const ADDRESS_N: usize; }
/// #[component(inputs = [C::ADDRESS_N])]
/// fn read<C: Memory>(_: &mut Builder<C>) {}
/// component_registry!(RAM: [read]);
/// const READ: usize = literal_id!(RAM; read);
/// // The default config implements Config but does not implement Memory.
/// let _ = RAM.target(read::ID).build(&());
/// ```
pub trait BuildComponent<C> {
    fn definition(config: &C) -> ComponentDefinition<C>;
}

/// A zero-sized description of how to instantiate the entries in declaration order.
#[doc(hidden)]
pub trait BuildRegistry<C> {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>);
}

impl<C, T: BuildComponent<C>> BuildRegistry<C> for std::marker::PhantomData<fn() -> T> {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>) {
        out.push(T::definition(config));
    }
}

impl<C> BuildRegistry<C> for () {
    fn definitions(&self, _: &C, _: &mut Vec<ComponentDefinition<C>>) {}
}

impl<C, H: BuildRegistry<C>, T: BuildRegistry<C>> BuildRegistry<C> for (H, T) {
    fn definitions(&self, config: &C, out: &mut Vec<ComponentDefinition<C>>) {
        self.0.definitions(config, out);
        self.1.definitions(config, out);
    }
}

#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct MetadataOnly;

#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum RegistryEntry<'a> {
    Component(RegisteredComponent),
    Registry(ComponentRegistry<'a, MetadataOnly>),
}

/// R describes the component list, independently of the program configuration.
#[derive(Clone, Copy)]
pub struct ComponentRegistry<'a, R> {
    #[doc(hidden)]
    pub entries: &'a [RegistryEntry<'a>],
    #[doc(hidden)]
    pub constructors: R,
}

enum Conflict {
    OutsideTable(ComponentId, usize),
    DuplicateComponent(ComponentId),
    DuplicatePin(ComponentId, ComponentId, usize),
}

impl<'a, R: Copy> ComponentRegistry<'a, R> {
    #[doc(hidden)]
    pub const fn metadata(self) -> ComponentRegistry<'a, MetadataOnly> {
        ComponentRegistry { entries: self.entries, constructors: MetadataOnly }
    }

    pub const fn len(self) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < self.entries.len() {
            count += match self.entries[i] {
                RegistryEntry::Component(_) => 1,
                RegistryEntry::Registry(registry) => registry.len(),
            };
            i += 1;
        }
        count
    }

    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    const fn entry(self, mut index: usize) -> RegisteredComponent {
        let mut i = 0;
        while i < self.entries.len() {
            match self.entries[i] {
                RegistryEntry::Component(component) => {
                    if index == 0 {
                        return component;
                    }
                    index -= 1;
                }
                RegistryEntry::Registry(registry) => {
                    let len = registry.len();
                    if index < len {
                        return registry.entry(index);
                    }
                    index -= len;
                }
            }
            i += 1;
        }
        panic!("component registry index");
    }

    pub const fn validate(self) {
        match self.conflict() {
            None => {}
            Some(Conflict::OutsideTable(..)) => panic!("pinned component ID is outside the dense table"),
            Some(Conflict::DuplicateComponent(..)) => panic!("duplicate component in registry"),
            Some(Conflict::DuplicatePin(..)) => panic!("duplicate pinned component ID"),
        }
    }

    const fn conflict(self) -> Option<Conflict> {
        let len = self.len();
        let mut i = 0;
        while i < len {
            let entry = self.entry(i);
            if let Some(id) = entry.pinned {
                if id >= len {
                    return Some(Conflict::OutsideTable(entry.id, id));
                }
            }
            let mut j = 0;
            while j < i {
                let previous = self.entry(j);
                if previous.id.same(entry.id) {
                    return Some(Conflict::DuplicateComponent(entry.id));
                }
                if let (Some(a), Some(b)) = (previous.pinned, entry.pinned) {
                    if a == b {
                        return Some(Conflict::DuplicatePin(previous.id, entry.id, a));
                    }
                }
                j += 1;
            }
            i += 1;
        }
        None
    }

    const fn pinned(self, id: usize) -> bool {
        let mut i = 0;
        let len = self.len();
        while i < len {
            if let Some(pin) = self.entry(i).pinned {
                if pin == id {
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    /// Resolve a named component in the flattened registry.
    pub const fn id(self, symbol: ComponentId) -> usize {
        self.find(symbol).expect("component is not in this registry")
    }

    const fn find(self, symbol: ComponentId) -> Option<usize> {
        let len = self.len();
        let mut i = 0;
        let mut next = 0;
        while i < len {
            let entry = self.entry(i);
            if let Some(pin) = entry.pinned {
                if entry.id.same(symbol) {
                    return Some(pin);
                }
            } else {
                while self.pinned(next) {
                    next += 1;
                }
                if entry.id.same(symbol) {
                    return Some(next);
                }
                next += 1;
            }
            i += 1;
        }
        None
    }

    pub const fn names<const N: usize>(self) -> [&'static str; N] {
        assert!(N == self.len(), "component name table size");
        self.validate();
        let mut names = [""; N];
        let mut i = 0;
        while i < N {
            let entry = self.entry(i);
            names[self.id(entry.id)] = entry.symbol;
            i += 1;
        }
        names
    }

    pub const fn symbols<const N: usize>(self) -> [&'static str; N] {
        assert!(N == self.len(), "component symbol table size");
        self.validate();
        let mut symbols = [""; N];
        let mut i = 0;
        while i < N {
            let component = self.entry(i).id;
            symbols[self.id(component)] = component.0;
            i += 1;
        }
        symbols
    }

    pub fn target(self, root: impl Into<ComponentId>) -> Target<'a, R> {
        Target { registry: self, root: root.into() }
    }
}

pub struct Target<'a, R> {
    registry: ComponentRegistry<'a, R>,
    root: ComponentId,
}

impl<R: Copy> Target<'_, R> {
    fn resolve(&self) -> Result<(u32, RegistryScope)> {
        if let Some(conflict) = self.registry.conflict() {
            let description = match conflict {
                Conflict::OutsideTable(component, id) => {
                    format!("component {} pins ID {id} outside the dense table", component.0)
                }
                Conflict::DuplicateComponent(component) => {
                    format!("component {} is listed more than once", component.0)
                }
                Conflict::DuplicatePin(a, b, id) => {
                    format!("components {} and {} both pin ID {id}", a.0, b.0)
                }
            };
            return Err(Error::Description(description));
        }
        let root = self.registry.find(self.root).ok_or_else(|| {
            Error::Description(format!("target {} is not in the component registry", self.root.0))
        })? as u32;
        let ids = (0..self.registry.len()).map(|i| {
            let id = self.registry.entry(i).id;
            (id.0, self.registry.id(id))
        }).collect();
        Ok((root, RegistryScope::enter(ids)))
    }

    fn specialize<C>(&self, config: &C) -> Vec<(RegisteredComponent, ComponentDefinition<C>)>
    where R: BuildRegistry<C> {
        let mut defs = Vec::with_capacity(self.registry.len());
        self.registry.constructors.definitions(config, &mut defs);
        assert_eq!(defs.len(), self.registry.len(), "registry constructor count");
        let mut entries: Vec<_> = defs.into_iter().enumerate()
            .map(|(i, def)| (self.registry.entry(i), def))
            .collect();
        entries.sort_unstable_by_key(|(entry, _)| self.registry.id(entry.id));
        entries
    }

    pub fn compile<C>(self, config: C, externals: Vec<External>) -> Result<Program>
    where R: BuildRegistry<C> {
        let (root, _scope) = self.resolve()?;
        let definitions = self.specialize(&config).into_iter()
            .map(|(_, definition)| Ok(match definition {
                ComponentDefinition::Build { .. } => return Err(Error::Description("use target.build for affine components".into())),
                ComponentDefinition::Dsl(definition) => LinkComponent::Dsl(definition),
                ComponentDefinition::Native(definition) => LinkComponent::Native(definition),
            }))
            .chain(externals.into_iter().map(|external| Ok(LinkComponent::External(external))))
            .collect::<Result<_>>()?;
        if let Some(symbol) = LINK_CONTEXT.with(|context| context.borrow().as_ref().unwrap().missing) {
            return Err(Error::Description(format!("component {symbol} is not in the selected registry")));
        }
        Program::link(root, definitions)
    }
}

impl super::typed::ComponentWord for super::build::AffineUN {
    fn constant_component_id(id: usize) -> Self {
        LINK_CONTEXT.with(|ctx| ctx.borrow().as_ref().unwrap().handles[id])
    }
}

pub(super) fn bind_ids<C: super::build::Config>(builder: &mut super::build::Builder<C>) {
    LINK_CONTEXT.with(|ctx| {
        let mut ctx = ctx.borrow_mut();
        let ctx = ctx.as_mut().expect("component requires linked registry");
        let n = C::COMPONENT_ID_N;
        let mut words = vec![0; (1usize << n).div_ceil(64)];
        ctx.handles = (0..ctx.ids.len()).map(|i| {
            words[0] = i as u64;
            builder.constant(n, &words)
        }).collect();
    });
}

impl<R: Copy> Target<'_, R> {
    pub fn build<C: super::build::Config>(self, config: &C) -> Result<super::build::BuiltProgram>
    where R: BuildRegistry<C> {
        let (root, _scope) = self.resolve()?;
        let n = C::COMPONENT_ID_N;
        let required = usize::BITS - self.registry.len().saturating_sub(1).leading_zeros();
        if n > super::build::uint::MAX_N {
            return Err(Error::Description(format!("unsupported component ID width U<{n}>")));
        }
        if (1usize << n) < required as usize {
            return Err(Error::Description("component ID width cannot represent registry".into()));
        }
        let mut cache = super::build::AffineCache::default();
        let definitions = self.specialize(config);
        let mut construct = |entry: &RegisteredComponent, definition: &ComponentDefinition<C>, bits, ids| {
            let ComponentDefinition::Build { inputs, build } = definition else {
                return Err(Error::Description(format!("{} requires the legacy compiler", entry.symbol)));
            };
            let mut builder = super::build::Builder::new(config, &[]);
            builder.slots.linked = true;
            builder.slots.bits = bits;
            builder.slots.ids = ids;
            builder.allocate_inputs(&inputs(&builder));
            bind_ids(&mut builder);
            *builder.affine_cache() = std::mem::take(&mut cache);
            build(&mut builder);
            cache = std::mem::take(builder.affine_cache());
            Ok(builder)
        };
        // Discover all endpoints before resolving forward references. Reuse
        // the first build directly for programs without named communication.
        let mut components = Vec::with_capacity(definitions.len());
        let mut declarations = Vec::with_capacity(definitions.len());
        for (entry, definition) in &definitions {
            let mut b = construct(entry, definition, 0, Vec::new())?;
            declarations.push((entry.id.0, std::mem::take(&mut b.slots.requests)));
            components.push((entry.id.0, b.finish()));
        }
        let (bits, resolved) = super::build::slots::resolve(&declarations)?;
        if declarations.iter().any(|(_, requests)| !requests.is_empty()) {
            components.clear();
            for (((entry, definition), (_, expected)), ids) in definitions.iter().zip(declarations).zip(resolved) {
                let b = construct(entry, definition, bits, ids)?;
                if b.slots.requests != expected {
                    return Err(Error::Description(format!("slot declarations changed between passes in {}", entry.symbol)));
                }
                components.push((entry.id.0, b.finish()));
            }
        }
        if let Some(symbol) = LINK_CONTEXT.with(|c| c.borrow().as_ref().unwrap().missing) {
            return Err(Error::Description(format!("unregistered component {symbol}")));
        }
        Ok(super::build::BuiltProgram::link(root as usize, n, bits, components))
    }
}

/// Resolves a component in the registry selected for this build and
/// constructs a constant word for the circuit's word type.
#[macro_export]
macro_rules! id {
    ($($name:ident)::+) => { $crate::dsl::typed::component_word($($name)::+::ID) };
}

/// Resolve an index in an explicit registry, or in the active link scope.
#[macro_export]
macro_rules! literal_id {
    (linked $($name:ident)::+) => {
        $crate::dsl::typed::linked_component_id($($name)::+::ID)
    };
    ($registry:expr; $($name:ident)::+) => {
        const { $registry.id($crate::dsl::typed::ComponentId::new($($name)::+::ID)) }
    };
}

/// Declare a reusable bundle with `component_registry!(pub BUNDLE: [foo, bar])`.
/// A bare list returns an anonymous registry. Both specialize at build time.
#[macro_export]
macro_rules! component_registry {
    ($vis:vis $name:ident : [$($entries:tt)*] $(,)?) => {
        $crate::component_registry!(@entries [$vis $name] [] $($entries)* ,);
    };
    (@entries $mode:tt [$($out:tt)*] ,) => {
        $crate::component_registry! { @entries $mode [$($out)*] }
    };
    // Named bundles hide component types, including private ones, behind a marker.
    (@entries [$vis:vis $name:ident] [$(($meta:expr, $ty:ty, $ctor:expr))*]) => {
        #[doc(hidden)]
        #[derive(Clone, Copy)]
        #[allow(non_camel_case_types)]
        $vis struct $name {}
        $vis const $name: $crate::dsl::typed::ComponentRegistry<'static, $name> =
            $crate::dsl::typed::ComponentRegistry { entries: &[$($meta,)*], constructors: $name {} };
        impl<__Config> $crate::dsl::typed::BuildRegistry<__Config> for $name
        where $($ty: $crate::dsl::typed::BuildRegistry<__Config>,)*
        {
            fn definitions(&self, config: &__Config, out: &mut ::std::vec::Vec<$crate::dsl::typed::ComponentDefinition<__Config>>) {
                $($crate::dsl::typed::BuildRegistry::definitions(&$ctor, config, out);)*
            }
        }
    };
    (@entries [] [$(($meta:expr, $ty:ty, $ctor:expr))*]) => {
        $crate::dsl::typed::ComponentRegistry {
            entries: &[$($meta,)*],
            constructors: $crate::component_registry!(@list $($ctor,)*),
        }
    };
    (@list) => { () };
    (@list $head:expr, $($rest:expr,)*) => {
        ($head, $crate::component_registry!(@list $($rest,)*))
    };
    (@entries $mode:tt [$($out:tt)*] ...$registry:path, $($rest:tt)*) => {
        $crate::component_registry! { @entries $mode [$($out)* (
            $crate::dsl::typed::RegistryEntry::Registry($registry.metadata()),
            $registry,
            $registry.constructors
        )] $($rest)* }
    };
    (@entries $mode:tt [$($out:tt)*] $($name:ident)::+ $(as $symbol:ident)? $(= $pin:expr)?, $($rest:tt)*) => {
        $crate::component_registry! { @entries $mode [$($out)* (
            $crate::dsl::typed::RegistryEntry::Component($crate::dsl::typed::RegisteredComponent::new(
                $crate::dsl::typed::ComponentId::new($($name)::+::ID),
                $crate::component_registry!(@symbol $($name)::+; $($symbol)?),
                $crate::component_registry!(@pin $($name)::+; $($pin)?),
            )),
            ::core::marker::PhantomData<fn() -> $($name)::+>,
            ::core::marker::PhantomData::<fn() -> $($name)::+>
        )] $($rest)* }
    };
    (@symbol $($name:ident)::+; $symbol:ident) => { stringify!($symbol) };
    (@symbol $($name:ident)::+;) => { $($name)::+::SYMBOL };
    (@pin $($name:ident)::+; $pin:expr) => { Some($pin) };
    (@pin $($name:ident)::+;) => { $($name)::+::PINNED_ID };
    (@entries $mode:tt [$($out:tt)*] $($rest:tt)+) => {
        compile_error!("expected component [as symbol] [= ID] or ...registry, followed by a comma")
    };
    ($($entries:tt)*) => { $crate::component_registry!(@entries [] [] $($entries)* ,) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::typed::{ComponentBuilder, Config, component};

    #[component(inputs = 0)]
    fn root<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[component(inputs = 0)]
    fn first<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[component(inputs = 0)]
    fn second<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
        b.receive(&[]);
    }

    #[test]
    fn nested_pins_take_priority_over_earlier_automatic_ids() {
        let inner = component_registry!(first as first_symbol = 1 - 1,);
        let registry = component_registry!(root as entry_symbol, ...inner, second,);
        assert_eq!(registry.names::<3>(), ["first_symbol", "entry_symbol", "second"]);
        assert_eq!(registry.id(ComponentId::new(first::ID)), 0);
        let linked = registry.target(root::ID).compile((), vec![]).unwrap();
        assert_eq!(linked.source.entry, 1);
        assert_eq!(linked.source.components.len(), 3);
    }

    #[test]
    fn conflicting_pins_across_nested_registries_are_rejected() {
        let inner = component_registry!(first = 0,);
        let registry = component_registry!(...inner, second = 0,);
        let error = registry.target(first::ID).compile((), vec![]).err().unwrap().to_string();
        assert!(error.contains("::first"));
        assert!(error.contains("::second"));
        assert!(error.contains("both pin ID 0"));
    }

    #[component]
    fn permutation((): ()) -> NativeDefinition {
        NativeDefinition::from_relation(
            crate::description::Relation::Keccak,
            25..50,
            0..25,
            crate::native_witness!(zoltraak_witness_runtime::keccak_f_frame),
        )
    }

    #[component(inputs = 25)]
    fn calls_native<'scope>(
        (): (),
        builder: &mut impl crate::dsl::typed::ComponentBuilder<'scope, 64, crate::dsl::typed::Config>,
    ) {
        use self::permutation as renamed;
        let args = builder.input_words::<25>();
        let returns = builder.call::<25>(&id!(renamed), &args);
        builder.return_words(&returns);
    }

    #[test]
    fn native_component_links_before_its_caller_and_runs_without_a_host() {
        let registry = component_registry!(calls_native, permutation = 0,);
        let linked = registry.target(calls_native::ID).compile((), vec![]).unwrap();
        let args = [7; 25];
        let execution = linked.run(1, &args, |_, _, _, _| panic!("unexpected advice")).unwrap();
        let frame = zoltraak_witness_runtime::keccak_f_frame(args);
        assert_eq!(execution.outputs, frame[..25]);
        assert_eq!(execution.frames[0], [frame.to_vec()]);
        let source = linked.rust_witness(0, &registry.names::<2>()).unwrap();
        assert!(source.contains("witness_native_0(h, 1,"));
        assert!(!source.contains("h.external("));

        use self::permutation as renamed;
        component_registry!(SWAPPED: [calls_native = 0, permutation = 1]);
        assert_eq!(literal_id!(SWAPPED; renamed), 1);
        let linked = SWAPPED.target(calls_native::ID).compile((), vec![]).unwrap();
        let execution = linked.run(0, &args, |_, _, _, _| panic!("unexpected advice")).unwrap();
        assert_eq!(execution.outputs, frame[..25]);
        assert_eq!(execution.frames[1], [frame.to_vec()]);

        let incomplete = component_registry!(calls_native,);
        let error = incomplete.target(calls_native::ID).compile((), vec![]).err().unwrap();
        assert!(error.to_string().contains(permutation::ID));
    }
}
