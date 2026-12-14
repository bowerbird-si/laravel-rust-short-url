use std::sync::{Arc, Mutex};

use laravel::event::Event;
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::testing::MakesConsoleRequests;
use laravel_rust_short_url::{ShortUrlService, ShortUrlServiceProvider, ShortUrlVisited};

pub fn app_builder(provider: ShortUrlServiceProvider) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://short.example.test")
        .with_providers(move |providers| {
            providers.add(provider);
        })
}

pub async fn migrate(app: &Application) {
    app.command("migrate --force").await.assert_successful();
}

pub async fn service() -> laravel::Result<laravel::container::Inject<ShortUrlService>> {
    laravel::resolve::<ShortUrlService>().await
}

#[derive(Clone, Default)]
pub struct Visits(Arc<Mutex<Vec<ShortUrlVisited>>>);

impl Visits {
    pub fn register(&self, app: ApplicationBuilder) -> ApplicationBuilder {
        let captured = self.clone();
        app.with_events(move |dispatcher, _| {
            dispatcher.listen_at_dispatch(move |event: Event<ShortUrlVisited>| {
                let captured = captured.clone();
                async move {
                    let visits = service().await?.visits(&event.short_url).await?;
                    assert!(visits.contains(&event.short_url_visit));
                    captured
                        .0
                        .lock()
                        .unwrap_or_else(|error| panic!("{error}"))
                        .push((*event).clone());
                    Ok::<(), laravel::Error>(())
                }
            });
        })
    }

    pub fn recorded(&self) -> Vec<ShortUrlVisited> {
        self.0.lock().unwrap_or_else(|error| panic!("{error}")).clone()
    }
}
