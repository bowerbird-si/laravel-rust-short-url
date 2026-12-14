use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::{IntoMiddleware, MiddlewareGroup};

use crate::{
    CsprngKeyGenerator, DefaultUserAgentDriver, ShortUrlConfig, ShortUrlError, ShortUrlResolver,
    ShortUrlService, ShortUrlSettings, ShortUrlStore, UrlKeyGenerator, UserAgentDriver, register_routes,
};

laravel::db::migrations!(fn bundled_migrations = "database/migrations");

/// The bundled migrations for PHP's `short_urls` and `short_url_visits` tables.
///
/// ```
/// use laravel::foundation::Application;
/// use laravel_rust_short_url::migrations;
///
/// let app = Application::configure().with_migrations(migrations());
/// ```
pub fn migrations() -> laravel::db::Migrations {
    bundled_migrations()
}

/// Registers storage, events, and routes corresponding to PHP's `ShortURLProvider`.
///
/// ```
/// use laravel::foundation::Application;
/// use laravel_rust_short_url::ShortUrlServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(ShortUrlServiceProvider::new());
/// });
/// ```
#[derive(Default)]
pub struct ShortUrlServiceProvider {
    config: Option<ShortUrlConfig>,
    key_generator: Option<Arc<dyn UrlKeyGenerator>>,
    user_agent: Option<Arc<dyn UserAgentDriver>>,
    middleware: MiddlewareGroup,
    middleware_names: Vec<String>,
    skip_migrations: bool,
}

impl ShortUrlServiceProvider {
    /// Register Laravel services as in PHP's `ShortURLProvider`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the values from PHP's `short-url` configuration.
    pub fn config(mut self, config: ShortUrlConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Set PHP's `url_key_generator` equivalent.
    pub fn with_key_generator(mut self, generator: Arc<dyn UrlKeyGenerator>) -> Self {
        self.key_generator = Some(generator);
        self
    }

    /// Set PHP's `user_agent_driver` equivalent.
    pub fn with_user_agent_driver(mut self, driver: Arc<dyn UserAgentDriver>) -> Self {
        self.user_agent = Some(driver);
        self
    }

    /// Add typed Laravel middleware in the order of PHP's `middleware` setting.
    pub fn with_middleware(mut self, middleware: impl IntoMiddleware) -> Self {
        self.middleware_names
            .push(std::any::type_name_of_val(&middleware).into());
        self.middleware.append(middleware);
        self
    }

    /// Skip automatic registration of PHP's package migrations.
    pub fn without_migrations(mut self) -> Self {
        self.skip_migrations = true;
        self
    }

    /// Mount the package handler as in PHP's `Builder::routes`.
    pub fn routes(&self, app: &mut Registrar, prefix: Option<&str>) {
        register_routes(app, prefix, self.middleware.clone());
    }

    fn settings(&self, config: &Config) -> ShortUrlConfig {
        self.config
            .clone()
            .unwrap_or_else(|| config.section::<ShortUrlSettings>().to_core_config())
    }
}

impl ServiceProvider for ShortUrlServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let mut config = self.settings(app.config());
        config.middleware.clone_from(&self.middleware_names);
        let app_url = app.config().app.url.clone();
        let migrate = app.config().section::<ShortUrlSettings>().migrations;
        let store = ShortUrlStore::new(&config);
        let generator = self.key_generator.clone().unwrap_or_else(|| {
            Arc::new(DefaultKeyGenerator(CsprngKeyGenerator::new(
                &config.key_salt,
                config.key_length,
                &config.alphabet,
            )))
        });
        let user_agent = self
            .user_agent
            .clone()
            .unwrap_or_else(|| Arc::new(DefaultUserAgentDriver));

        if migrate && !self.skip_migrations {
            app.migrations().add(migrations());
        }
        if !config.disable_default_route {
            self.routes(app, config.prefix.as_deref());
        }

        app.instance(store.clone());
        app.instance(ShortUrlResolver::new(store.clone(), user_agent.clone()));
        app.instance(ShortUrlService::new(store, config, app_url, generator.clone()));
        app.instance_as::<dyn UrlKeyGenerator>(generator);
        app.instance_as::<dyn UserAgentDriver>(user_agent);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = self.settings(app.config());
        if config.middleware.iter().any(|name| !name.is_empty()) {
            return Err(ShortUrlError::ConfigValidation {
                field: "middleware".into(),
                message: "Attach typed middleware with ShortUrlServiceProvider::with_middleware".into(),
            }
            .into());
        }
        if config.validate_config {
            config.validate()?;
        }
        Ok(())
    }
}

// Invalid settings can be deferred until generation when boot validation is disabled.
struct DefaultKeyGenerator(Result<CsprngKeyGenerator, ShortUrlError>);

impl UrlKeyGenerator for DefaultKeyGenerator {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        self.0.as_ref().map_err(Clone::clone)?.generate_random()
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        self.0.as_ref().map_err(Clone::clone)?.generate_key_using(seed)
    }
}
