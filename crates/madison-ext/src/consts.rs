//! Consts which may be useful to share between modules.

pub const ETAG_KEY_HEADERS: [&str; 2] = ["etag", "last-modified"];

pub const DISTS: &str = "dists";
pub const DISTS_WITH_TRAILING_SLASH: &str = "dists/";

pub const ORDERED_RELEASE_FILE_BASENAMES: [&str; 2] = ["Release", "InRelease"];

pub const RELEASE_FILE_SUM_KEYS: [&str; 3] = ["MD5Sum", "SHA1", "SHA256"];

pub const PACKAGE_INDEX_FILE_STEMS: [&str; 2] = ["Packages", "Sources"];

pub const XZ_EXTENSIONS: [&str; 1] = [".xz"];
pub const GZ_EXTENSIONS: [&str; 1] = [".gz"];
pub const BZ2_EXTENSIONS: [&str; 2] = [".bz2", ".bzip2"];
pub const SUPPORTED_PACKAGE_INDEX_FILE_EXTENSIONS: [&str; 5] = [".xz", ".gz", ".bz2", ".bzip2", ""];

pub const PRESERVE_KEYS: [&str; 3] = ["Package: ", "Version: ", "Source: "];
