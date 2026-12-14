use laravel::event::Event;

use crate::{ShortUrl, ShortUrlVisit};

/// PHP's `ShortURLVisited` event, emitted after the visit is committed.
///
/// ```
/// use laravel::{Application, event::Event};
/// use laravel_rust_short_url::ShortUrlVisited;
///
/// let app = Application::configure().with_events(|events, _| {
///     events.listen(|event: Event<ShortUrlVisited>| async move {
///         assert_eq!(event.short_url.id, event.short_url_visit.short_url_id);
///     });
/// });
/// ```
#[derive(Clone, Debug, Event)]
pub struct ShortUrlVisited {
    /// The short URL redeemed by the request.
    pub short_url: ShortUrl,
    /// The visit written before dispatch.
    pub short_url_visit: ShortUrlVisit,
}
