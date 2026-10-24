use reqwest::Url;

const RELEASE_FILE_BASENAMES: [&str; 2] = ["Release", "InRelease"];

pub fn strip_release_file_basename(url: Url) -> Url {
    if let Some(basename) = url.path_segments().unwrap().last()
        && RELEASE_FILE_BASENAMES.contains(&basename)
    {
        let mut url = url.clone();
        url.path_segments_mut().unwrap().pop();
        url
    } else {
        url
    }
}

#[cfg(test)]
mod tests {
    use crate::process_release_file::strip_release_file_basename;
    use crate::process_release_file::*;
    use reqwest::Url;

    #[test]
    fn strips_filename() {
        let url = Url::parse("https://deb.debian.org/debian/dists/trixie/InRelease").unwrap();
        let result = strip_release_file_basename(url);
        assert_eq!(result.as_str(), "https://deb.debian.org/debian/dists/trixie");
    }

    #[test]
    fn does_not_strip_dir() {
        let url = Url::parse("https://deb.debian.org/debian/dists/trixie/").unwrap();
        let result = strip_release_file_basename(url);
        assert_eq!(result.as_str(), "https://deb.debian.org/debian/dists/trixie/");
    }
}