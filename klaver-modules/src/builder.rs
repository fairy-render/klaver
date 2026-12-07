use std::borrow::Cow;

use crate::{
    GlobalBuilder, GlobalInfo, Globals, Loader, ModuleBuilder, ModuleInfo, Resolver, Typings,
    environ::Environ, environ_builder::EnvBuilder, loader::ModuleLoader, loaders::BuiltinLoader,
    resolvers::BuiltinResolver,
};
#[derive(Default)]
pub struct Builder {
    modules: EnvBuilder,
    typings: Typings,
    resolvers: Vec<Box<dyn Resolver + Send + Sync>>,
    loaders: Vec<Box<dyn Loader + Send + Sync>>,
    cache: bool,
}

impl Builder {
    pub fn new() -> Builder {
        Builder {
            modules: EnvBuilder::default(),
            typings: Typings::default(),
            resolvers: Vec::default(),
            loaders: Vec::default(),
            cache: false,
        }
    }

    pub fn cache(mut self, on: bool) -> Self {
        self.cache = on;
        self
    }

    /// Add a custom loader to the environment.
    /// Loaders are responsible for loading modules from various sources.
    pub fn loader<L: Loader + Send + Sync + 'static>(mut self, loader: L) -> Self {
        self.loaders.push(Box::new(loader));
        self
    }

    /// Add a custom resolver to the environment.
    /// Resolvers are responsible for resolving module names to their corresponding modules.
    pub fn resolver<R: Resolver + Send + Sync + 'static>(mut self, resolver: R) -> Self {
        self.resolvers.push(Box::new(resolver));
        self
    }

    /// Add a module to the environment.
    pub fn module<M: ModuleInfo>(mut self) -> Self {
        M::register(&mut ModuleBuilder::new(
            &mut self.modules,
            &mut self.typings,
        ));

        if let Some(typings) = M::typings() {
            self.typings.add_module(M::NAME, typings);
        }
        self
    }

    /// Add a global to the environment.
    pub fn global<G: GlobalInfo>(mut self) -> Self {
        G::register(&mut GlobalBuilder::new(
            &mut self.modules,
            &mut self.typings,
        ));

        if let Some(typings) = G::typings() {
            self.typings.add_global(typings);
        }

        self
    }

    /// Add a module given as JavaScript source. The builtin resolver and
    /// loader serve it under `name`, like the modules of [`module`](Self::module).
    pub fn source_module(mut self, name: impl Into<String>, source: impl Into<Vec<u8>>) -> Self {
        self.modules.register_source(name.into(), source.into());
        self
    }

    /// Add the TypeScript declarations of the module `name`.
    pub fn typings(
        mut self,
        name: impl Into<Cow<'static, str>>,
        content: impl Into<Cow<'static, str>>,
    ) -> Self {
        self.typings.add_module(name, content);
        self
    }

    /// Add global TypeScript declarations.
    pub fn global_typings(mut self, content: impl Into<Cow<'static, str>>) -> Self {
        self.typings.add_global(content);
        self
    }

    /// The declarations collected so far.
    pub fn typings_ref(&self) -> &Typings {
        &self.typings
    }

    /// Build the environment with the provided modules, resolvers, and loaders.
    pub fn build(self) -> Environ {
        let mut resolvers = Vec::<Box<dyn Resolver + Send + Sync>>::default();

        // Builtins resolver
        let mut builtin_resolver = BuiltinResolver::default();

        for module in self
            .modules
            .modules
            .keys()
            .chain(self.modules.modules_src.keys())
        {
            builtin_resolver.add_module(module);
        }

        resolvers.push(Box::new(builtin_resolver));
        resolvers.extend(self.resolvers);

        // Builtin loaders
        let mut loaders = Vec::<Box<dyn Loader + Send + Sync>>::default();
        let builtin_loader = BuiltinLoader {
            modules: self.modules.modules,
            modules_src: self.modules.modules_src,
        };

        loaders.push(Box::new(builtin_loader));
        loaders.extend(self.loaders);

        let modules = ModuleLoader::new(resolvers, loaders);
        let globals = Globals::new(self.modules.globals);

        Environ::new(modules, globals, self.typings)
    }
}
