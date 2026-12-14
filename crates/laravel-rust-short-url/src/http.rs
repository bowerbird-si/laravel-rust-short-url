use laravel::container::{Inject, Registrar};
use laravel::http::MiddlewareGroup;
use laravel::http::{IntoResponse, Method, Redirect, Request, Response, StatusCode};
use laravel_rust_short_url_core::config::route_path;

use crate::{ShortUrlError, ShortUrlResolver, VisitRequest};

/// Mount PHP's `short-url.invoke` equivalent.
///
/// Laravel for Rust identifies the route by [`handle_redirect`]. This helper can be called
/// from an application's service registration when automatic registration is disabled.
///
/// ```
/// use laravel::{Application, http::MiddlewareGroup};
/// use laravel_rust_short_url::register_routes;
///
/// let app = Application::configure().with_services(|app| {
///     register_routes(app, Some("/go"), MiddlewareGroup::new());
/// });
/// ```
pub fn register_routes(app: &mut Registrar, prefix: Option<&str>, middleware: MiddlewareGroup) {
    let path = route_path(prefix);
    app.routing().routes(move |route| {
        route.get(&path, handle_redirect).middleware(middleware);
    });
}

/// Handle PHP's `ShortURLController` route.
///
/// A custom route must name its final path parameter `shortURLKey`.
///
/// ```
/// use laravel::routing::Router;
/// use laravel_rust_short_url::handle_redirect;
///
/// fn routes(route: &mut Router) {
///     route.get("/go/{shortURLKey}", handle_redirect);
/// }
/// ```
pub async fn handle_redirect(
    resolver: Inject<ShortUrlResolver>,
    request: Request,
) -> laravel::Result<Response> {
    if request.method() != Method::GET {
        return Ok((StatusCode::METHOD_NOT_ALLOWED, [("allow", "GET")]).into_response());
    }
    // The router decodes its parameter. Storage uses the canonical form-encoded path segment
    // produced by the builder, including '+' for spaces and '%2B' for literal plus signs.
    let Some(key) = request
        .route("shortURLKey")
        .and_then(|_| request.uri().path().rsplit('/').next())
        .filter(|key| !key.is_empty())
    else {
        return Ok(not_found());
    };
    let mut visit = VisitRequest::default();
    visit.query_string = request.uri().query().map(str::to_owned);
    visit.ip_address = Some(request.ip().to_string());
    visit.user_agent = request.header("user-agent").map(str::to_owned);
    visit.referer_url = request.header("referer").map(str::to_owned);

    match resolver.handle_visit(key, &visit).await {
        Ok((link, _, target)) => {
            let mut redirect = Redirect::to(target).status(link.redirect_status_code);
            if link.single_use || link.deactivated_at.is_some() {
                redirect = redirect.with_header("cache-control", "private, no-store");
            }
            Ok(redirect.into_response())
        }
        Err(
            ShortUrlError::NotFound
            | ShortUrlError::SingleUseExhausted
            | ShortUrlError::NotYetActive
            | ShortUrlError::Deactivated
            | ShortUrlError::InvalidDestinationUrl { .. }
            | ShortUrlError::DisallowedScheme { .. }
            | ShortUrlError::InvalidRedirectStatusCode { .. },
        ) => Ok(not_found()),
        Err(error) => Err(error.into()),
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, [("cache-control", "private, no-store")]).into_response()
}
