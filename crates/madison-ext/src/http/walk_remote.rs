use std::collections::HashSet;

use url::Url;
use tl::{self, NodeHandle, Parser};
use crate::http::HTTP_CLIENT;

/// Caller should ensure parent ends in a trailing slash.
/// Returns None if it does not resolve to a child of the parent URL.
fn as_child_of(parent: &Url, child: &str) -> Option<Url> {
    if child.starts_with('#') || child.starts_with('?') {
        return None
    }

    let joined = parent.join(child).expect(&format!("Expected parent URL to be a valid base, got {parent}"));
    if joined.as_str().starts_with(parent.as_str()) {
        Some(joined)
    } else {
        None
    }
}

fn get_href_attribute<R>(node_handle: NodeHandle, parser: &Parser, map: impl Fn(&str) -> R) -> Option<R> {
    let node = node_handle.get(parser).expect("Node handle should originate from given parser");
    let tag = node.as_tag()?;
    let href_bytes = tag.attributes().get("href")??;
    let href_str_cow= href_bytes.as_utf8_str();
    let href_str = href_str_cow.as_ref();

    let r = map(href_str);
    Some(r)
}

fn list_children_from_html(html: &str, parent: Url) -> HashSet<Url> {
    let dom = tl::parse(html, tl::ParserOptions::default()).expect("String too long");

    dom.query_selector("a[href]")
        .expect("couldn't parse selector")
        .map(|node_handle| {
            get_href_attribute(
                node_handle, 
                dom.parser(), 
                |s| as_child_of(&parent, s),
            )
        })
        .flatten()
        .flatten()
        .collect()
}

/// Fetch the HTML page and, as long as it is an HTTP file 
/// server directory index, list the child files and directories.
pub async fn list_children(mut url: Url) -> reqwest::Result<HashSet<Url>> {
    let html = HTTP_CLIENT.get(url.clone())
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    
    url.path_segments_mut().unwrap().pop_if_empty().push("");
    Ok(list_children_from_html(&html, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_children_from_html() {
        let result = list_children_from_html(TEST_HTML, TEST_HTML_URL.parse().unwrap());

        assert!(!result.iter().any(|url| url.as_str().contains("gif")));
        assert!(!result.iter().any(|url| url.as_str() == "https://deb.debian.org/"));

        // This file is linked multiple times. Make sure we only return it once
        assert_eq!(result.iter().filter(|url| url.as_str() == "https://deb.debian.org/debian/README.CD-manufacture").count(), 1);

        // Make sure we return a directory (and its link has a trailing slash)
        assert!(result.iter().any(|url| url.as_str() == "https://deb.debian.org/debian/dists/"));
    }

    const TEST_HTML_URL: &str = "https://deb.debian.org/debian/";
    const TEST_HTML: &str = r#"
        <!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd">
        <html>
        <head>
        <title>Index of /debian</title>
        </head>
        <body>
        <h1>Index of /debian</h1>
        <table>
        <tr><th valign="top"><img src="/icons/blank.gif" alt="[ICO]"></th><th><a href="?C=N;O=D">Name</a></th><th><a href="?C=M;O=A">Last modified</a></th><th><a href="?C=S;O=A">Size</a></th></tr>
        <tr><th colspan="4"><hr></th></tr>
        <tr><td valign="top"><img src="/icons/back.gif" alt="[PARENTDIR]"></td><td><a href="/">Parent Directory</a></td><td>&nbsp;</td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/hand.right.gif" alt="[   ]"></td><td><a href="README">README</a></td><td align="right">2026-09-12 07:22  </td><td align="right">1.2K</td></tr>
        <tr><td valign="top"><img src="/icons/unknown.gif" alt="[   ]"></td><td><a href="README.CD-manufacture">README.CD-manufacture</a></td><td align="right">2010-06-26 09:52  </td><td align="right">1.3K</td></tr>
        <tr><td valign="top"><img src="/icons/text.gif" alt="[TXT]"></td><td><a href="README.html">README.html</a></td><td align="right">2026-09-12 07:22  </td><td align="right">2.8K</td></tr>
        <tr><td valign="top"><img src="/icons/text.gif" alt="[TXT]"></td><td><a href="README.mirrors.html">README.mirrors.html</a></td><td align="right">2017-03-04 20:08  </td><td align="right">291 </td></tr>
        <tr><td valign="top"><img src="/icons/text.gif" alt="[TXT]"></td><td><a href="README.mirrors.txt">README.mirrors.txt</a></td><td align="right">2017-03-04 20:08  </td><td align="right"> 86 </td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="dists/">dists/</a></td><td align="right">2026-09-12 07:23  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="doc/">doc/</a></td><td align="right">2026-11-11 19:52  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/unknown.gif" alt="[   ]"></td><td><a href="extrafiles">extrafiles</a></td><td align="right">2026-11-11 20:13  </td><td align="right">195K</td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="indices/">indices/</a></td><td align="right">2026-11-11 20:13  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/compressed.gif" alt="[   ]"></td><td><a href="ls-lR.gz">ls-lR.gz</a></td><td align="right">2026-11-11 20:09  </td><td align="right"> 15M</td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="pool/">pool/</a></td><td align="right">2022-10-05 17:09  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="project/">project/</a></td><td align="right">2008-11-17 23:05  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="tools/">tools/</a></td><td align="right">2012-10-10 16:29  </td><td align="right">  - </td></tr>
        <tr><td valign="top"><img src="/icons/folder.gif" alt="[DIR]"></td><td><a href="zzz-dists/">zzz-dists/</a></td><td align="right">2025-08-09 12:48  </td><td align="right">  - </td></tr>
        <tr><th colspan="4"><hr></th></tr>
        </table>
        <!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01 Transitional//EN">
        <html>
        <head>
        <title>Debian Archive</title>
        <meta name="Modified" content="2026-09-12">
        </head>
        <body>

        <h1>Debian Archive</h1>

        <p>See <a href="https://www.debian.org/">https://www.debian.org/</a>
        for information about Debian GNU/Linux.</p>

        <h2>Current Releases</h2>

        <p>Four Debian releases are available on the main site:</p>

        <blockquote>
        <dl>

        <dt><a href="dists/bullseye/">Debian 11.11, or bullseye</a></dt>
        <dd>Debian 11.11 was released Saturday, 31st August 2024.
        <a href="https://www.debian.org/releases/bullseye/amd64/">Installation
        and upgrading instructions</a>,
        <a href="https://www.debian.org/releases/bullseye/">More information</a>
        </dd>

        <dt><a href="dists/bookworm/">Debian 12.15, or bookworm</a></dt>
        <dd>Debian 12.15 was released Saturday, 11th July 2026.
        <a href="https://www.debian.org/releases/bookworm/amd64/">Installation
        and upgrading instructions</a>,
        <a href="https://www.debian.org/releases/bookworm/">More information</a>
        </dd>

        <dt><a href="dists/trixie/">Debian 13.7, or trixie</a></dt>
        <dd>Debian 13.7 was released Saturday, 12th September 2026.
        <a href="https://www.debian.org/releases/trixie/amd64/">Installation
        and upgrading instructions</a>,
        <a href="https://www.debian.org/releases/trixie/">More information</a>
        </dd>

        <dt><a href="dists/testing/">Testing, or forky</a></dt>
        <dd>The current tested development snapshot is named forky.<br>
        Packages which have been tested in unstable and passed automated
        tests propagate to this release.<br>
        <a href="https://www.debian.org/releases/testing/">More information</a>
        </dd>

        <dt><a href="dists/unstable/">Unstable, or sid</a></dt>
        <dd>The current development snapshot is named sid.<br>
        Untested candidate packages for future releases.<br>
        <a href="https://www.debian.org/releases/unstable/">More information</a>
        </dd>
        </dl>
        </blockquote>

        <h2>Old Releases</h2>

        <p>Older releases of Debian are at
        <a href="http://archive.debian.org/debian-archive/">http://archive.debian.org/debian-archive</a>
        <br>
        <a href="https://www.debian.org/distrib/archive">More information</a>
        </p>

        <h2>CDs</h2>

        <p>For more information about Debian CDs, please see
        <a href="README.CD-manufacture">README.CD-manufacture</a>.
        <br>
        <a href="https://www.debian.org/CD/">Further information</a>
        </p>

        <h2>Mirrors</h2>

        <p>For more information about Debian mirrors, please see
        <a href="README.mirrors.html">README.mirrors.html</a>.
        <br>
        <a href="https://www.debian.org/mirror/">Further information</a>
        </p>

        <h2>Other directories</h2>

        <table border="0" summary="Other directories">
        <tr><td><a href="doc/">doc</a></td>          <td>Debian documentation.</td></tr>
        <tr><td><a href="indices/">indices</a></td>  <td>Various indices of the site.</td></tr>
        <tr><td><a href="project/">project</a></td>  <td>Experimental packages and other miscellaneous files.</td></tr>
        </table>

        </body>
        </html>
        </body></html>
    "#;
}