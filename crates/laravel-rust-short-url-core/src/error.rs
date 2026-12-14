//! Typed errors corresponding to PHP's `ShortURLException` and `ValidationException`.

/// An error while configuring, generating, storing, or resolving a short URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ShortUrlError {
    /// PHP's builder received no destination.
    #[error("No destination URL has been set.")]
    MissingDestinationUrl,
    /// The destination failed URL validation.
    #[error("Invalid destination URL: {reason}")]
    InvalidDestinationUrl {
        /// The validation rule that failed.
        reason: String,
    },
    /// The scheme is outside the configured HTTP(S) allowlist.
    #[error("Destination scheme is disallowed: {scheme}")]
    DisallowedScheme {
        /// The parsed scheme.
        scheme: String,
    },
    /// PHP's `Builder::redirectStatusCode` requires a 3xx status.
    #[error("The redirect status code must be a valid redirect HTTP status code.")]
    InvalidRedirectStatusCode {
        /// The supplied status.
        code: i32,
    },
    /// The key cannot be stored as a single URL path segment.
    #[error("Invalid URL key: {reason}")]
    InvalidUrlKey {
        /// The validation rule that failed.
        reason: String,
    },
    /// PHP's `Builder::checkKeyDoesNotExist` found a duplicate.
    #[error("A short URL with this key already exists.")]
    DuplicateUrlKey {
        /// The conflicting key.
        key: String,
    },
    /// PHP's `Builder::activateAt` was given a past timestamp.
    #[error("The activation date must not be in the past.")]
    ActivationInPast,
    /// PHP's `Builder::deactivateAt` was given a past timestamp.
    #[error("The deactivation date must not be in the past.")]
    DeactivationInPast,
    /// Deactivation was scheduled before activation.
    #[error("The deactivation date must not be before the activation date.")]
    DeactivationBeforeActivation,
    /// PHP's `Validation::validateConfig` rejected a setting.
    #[error("Invalid configuration for {field}: {message}")]
    ConfigValidation {
        /// The configuration key.
        field: String,
        /// The validation rule that failed.
        message: String,
    },
    /// Every candidate in the retry budget collided.
    #[error("No unique URL key found in {attempts} attempts.")]
    KeyGenerationExhausted {
        /// The number of candidates tried.
        attempts: usize,
    },
    /// The operating system could not supply randomness.
    #[error("Random key generation failed: {reason}")]
    EntropyUnavailable {
        /// The entropy provider's error.
        reason: String,
    },
    /// PHP's `ShortURL::findByKey` found no record.
    #[error("Short URL not found.")]
    NotFound,
    /// PHP's resolver would block a previously visited single-use link.
    #[error("This single-use short URL has already been visited.")]
    SingleUseExhausted,
    /// PHP's resolver would block a link before its activation time.
    #[error("This short URL is not yet active.")]
    NotYetActive,
    /// PHP's resolver would block a link after its deactivation time.
    #[error("This short URL has deactivated.")]
    Deactivated,
    /// The storage adapter failed to complete an operation.
    #[error("Short URL storage failed: {message}")]
    Store {
        /// A description suitable for the caller.
        message: String,
    },
}
