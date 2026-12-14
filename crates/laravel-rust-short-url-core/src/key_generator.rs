//! Key generation corresponding to PHP's `UrlKeyGenerator` interface.

use crate::{
    ShortUrlError,
    config::validate_key_settings,
    url::{encode_url_key, validate_url_key},
};

/// PHP's `UrlKeyGenerator` contract with a distinct entry point for random keys.
pub trait UrlKeyGenerator: Send + Sync {
    /// Generates a key without an explicit seed.
    fn generate_random(&self) -> Result<String, ShortUrlError>;

    /// Matches PHP's `UrlKeyGenerator::generateKeyUsing` with an optional seed.
    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError>;
}

/// Generates random keys with system entropy and handles explicit seeds using Hashids.
#[derive(Debug, Clone)]
pub struct CsprngKeyGenerator {
    alphabet: Vec<u8>,
    hashids: HashidsKeyGenerator,
}

impl CsprngKeyGenerator {
    /// Creates a generator using PHP's `key_salt`, `key_length`, and `alphabet` settings.
    pub fn new(salt: &str, key_length: usize, alphabet: &str) -> Result<Self, ShortUrlError> {
        let hashids = HashidsKeyGenerator::new(salt, key_length, alphabet)?;
        Ok(Self {
            alphabet: alphabet.as_bytes().to_vec(),
            hashids,
        })
    }
}

impl UrlKeyGenerator for CsprngKeyGenerator {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        random_key(&self.alphabet, self.hashids.key_length)
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        self.hashids.generate_key_using(seed)
    }
}

fn random_key(alphabet: &[u8], length: usize) -> Result<String, ShortUrlError> {
    let mut key = String::with_capacity(length);
    let mut bytes = [0; 32];
    let limit = 256 - 256 % alphabet.len();
    while key.len() < length {
        getrandom::fill(&mut bytes).map_err(|error| ShortUrlError::EntropyUnavailable {
            reason: error.to_string(),
        })?;
        for sample in bytes {
            let sample = usize::from(sample);
            if sample < limit {
                key.push(char::from(alphabet[sample % alphabet.len()]));
                if key.len() == length {
                    break;
                }
            }
        }
    }
    validate_url_key(&key)?;
    Ok(key)
}

/// Encodes explicit seeds as PHP's `KeyGenerator` does with Hashids 5.1.0.
#[derive(Debug, Clone)]
pub struct HashidsKeyGenerator {
    salt: Vec<u32>,
    key_length: usize,
    original_alphabet: Vec<u8>,
    alphabet: Vec<u8>,
    guards: Vec<u8>,
}

impl HashidsKeyGenerator {
    /// Builds the seeded generator from PHP's salt, minimum key length, and alphabet.
    pub fn new(salt: &str, key_length: usize, alphabet: &str) -> Result<Self, ShortUrlError> {
        validate_key_settings(key_length, salt, alphabet)?;
        const SEPARATORS: &[u8] = b"cfhistuCFHISTU";
        let original_alphabet = alphabet.as_bytes().to_vec();
        let mut alphabet: Vec<_> = alphabet
            .bytes()
            .filter(|byte| !SEPARATORS.contains(byte))
            .collect();
        let separators = original_alphabet.len() - alphabet.len();
        // Hashids reserves at least ceil(alphabet length / 3.5) separators.
        let additional = (2 * alphabet.len()).div_ceil(7).saturating_sub(separators);
        alphabet.drain(..additional);
        let salt: Vec<_> = salt.chars().map(u32::from).collect();
        shuffle(&mut alphabet, &salt);
        // With the minimum 16-symbol alphabet and at most 14 separators,
        // two remaining symbols take their single guard from the separators.
        let guard_count = alphabet.len().div_ceil(12);
        let guards = if alphabet.len() < 3 {
            let mut separators: Vec<_> = SEPARATORS
                .iter()
                .copied()
                .filter(|byte| original_alphabet.contains(byte))
                .collect();
            shuffle(&mut separators, &salt);
            separators[..guard_count].to_vec()
        } else {
            alphabet.drain(..guard_count).collect()
        };
        Ok(Self {
            salt,
            key_length,
            original_alphabet,
            alphabet,
            guards,
        })
    }

    /// Encodes one nonnegative integer as in PHP's `Hashids::encode`.
    pub fn encode(&self, seed: u64) -> String {
        let number_hash = (seed % 100) as usize;
        let mut alphabet = self.alphabet.clone();
        let lottery = alphabet[number_hash % alphabet.len()];
        let round_salt: Vec<_> = std::iter::once(u32::from(lottery))
            .chain(self.salt.iter().copied())
            .chain(alphabet.iter().copied().map(u32::from))
            .take(alphabet.len())
            .collect();
        shuffle(&mut alphabet, &round_salt);

        let radix = alphabet.len() as u64;
        let mut remaining = seed;
        let mut digits = Vec::new();
        loop {
            digits.push(alphabet[(remaining % radix) as usize]);
            remaining /= radix;
            if remaining == 0 {
                break;
            }
        }
        let mut encoded = vec![lottery];
        encoded.extend(digits.into_iter().rev());
        if encoded.len() < self.key_length {
            encoded.insert(
                0,
                self.guards[(number_hash + usize::from(lottery)) % self.guards.len()],
            );
            if encoded.len() < self.key_length {
                encoded.push(self.guards[(number_hash + usize::from(encoded[2])) % self.guards.len()]);
            }
        }

        let midpoint = alphabet.len() / 2;
        while encoded.len() < self.key_length {
            let round_salt: Vec<_> = alphabet.iter().copied().map(u32::from).collect();
            shuffle(&mut alphabet, &round_salt);
            let mut padded = alphabet[midpoint..].to_vec();
            padded.extend_from_slice(&encoded);
            padded.extend_from_slice(&alphabet[..midpoint]);
            let excess = padded.len().saturating_sub(self.key_length);
            encoded = padded[excess / 2..padded.len() - excess.div_ceil(2)].to_vec();
        }
        encoded.into_iter().map(char::from).collect()
    }
}

impl UrlKeyGenerator for HashidsKeyGenerator {
    fn generate_random(&self) -> Result<String, ShortUrlError> {
        random_key(&self.original_alphabet, self.key_length)
    }

    fn generate_key_using(&self, seed: Option<u64>) -> Result<String, ShortUrlError> {
        match seed {
            Some(seed) => {
                let key = self.encode(seed);
                validate_url_key(&key)?;
                Ok(key)
            }
            None => self.generate_random(),
        }
    }
}

fn shuffle(alphabet: &mut [u8], salt: &[u32]) {
    let mut total = 0;
    for (round, index) in (1..alphabet.len()).rev().enumerate() {
        let offset = round % salt.len();
        let value = salt[offset] as usize;
        total += value;
        alphabet.swap(index, (value + offset + total) % index);
    }
}

/// Tries random candidates until the storage lookup reports a free key or the budget runs out.
///
/// The adapter must enforce uniqueness when inserting the generated key.
pub fn generate_unique_key(
    generator: &dyn UrlKeyGenerator,
    max_attempts: usize,
    mut exists: impl FnMut(&str) -> Result<bool, ShortUrlError>,
) -> Result<String, ShortUrlError> {
    for _ in 0..max_attempts {
        let key = encode_url_key(&generator.generate_random()?)?;
        if !exists(&key)? {
            return Ok(key);
        }
    }
    Err(ShortUrlError::KeyGenerationExhausted {
        attempts: max_attempts,
    })
}
