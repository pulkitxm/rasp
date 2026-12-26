mod keys;

use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("HardCodedCryptoKey", |_| Box::new(keys::hard_coded_keys)),
    ("InsecureCryptoIv", |_| Box::new(keys::hard_coded_vectors)),
];
