//! Register the provider in an application and call the link builder after migrating.

use laravel::{container, foundation::Application};
use laravel_rust_short_url::{ShortUrl, ShortUrlService, ShortUrlServiceProvider, Timestamp};

/// Create a link from an application command or handler.
pub async fn create_link(expires_at: Timestamp) -> laravel::Result<ShortUrl> {
    let short_urls = container::resolve::<ShortUrlService>().await?;
    let link = short_urls
        .builder()?
        .destination_url("https://example.com/guide")
        .single_use(true)
        .deactivate_at(expires_at)
        .forward_query_params(true)
        .track_visits(true)
        .track_ip_address(false)
        .make()
        .await?;
    Ok(link)
}

fn main() {
    let _app = Application::configure().with_providers(|providers| {
        providers.add(ShortUrlServiceProvider::new());
    });
}
