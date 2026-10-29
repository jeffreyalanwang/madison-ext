use reqwest::Url;

const RELEASE_FILE_BASENAMES: [&str; 2] = ["Release", "InRelease"];

/// Must return a value with a trailing slash
/// (to indicate that it is a directory).
pub fn strip_release_file_basename(url: &mut Url) {
    if let Some(basename) = url.path_segments().unwrap().last()
        && RELEASE_FILE_BASENAMES.contains(&basename)
    {
        url.path_segments_mut().unwrap().pop();
    }

    // add trailing slash
    url.path_segments_mut().unwrap()
        .pop_if_empty()
        .push(""); 
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::Url;

    #[test]
    fn strips_filename() {
        let mut url = Url::parse("https://deb.debian.org/debian/dists/trixie/InRelease").unwrap();
        strip_release_file_basename(&mut url);
        assert_eq!(url.as_str(), "https://deb.debian.org/debian/dists/trixie/");
    }

    #[test]
    fn does_not_strip_dir() {
        let mut url = Url::parse("https://deb.debian.org/debian/dists/trixie/").unwrap();
        let result = strip_release_file_basename(&mut url);
        assert_eq!(url.as_str(), "https://deb.debian.org/debian/dists/trixie/");
    }
}