use crate::url::host;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Page,
    Image,
    Font,
    Media,
    Other,
}

const ADS: &[&str] = &[
    "2mdn.net",
    "3lift.com",
    "adform.net",
    "adition.com",
    "adnxs.com",
    "ads-twitter.com",
    "adsafeprotected.com",
    "adservice.google.com",
    "adsrvr.org",
    "amazon-adsystem.com",
    "amplitude.com",
    "analytics.tiktok.com",
    "appsflyer.com",
    "bat.bing.com",
    "bidswitch.net",
    "bluekai.com",
    "casalemedia.com",
    "chartbeat.com",
    "clarity.ms",
    "criteo.com",
    "criteo.net",
    "ct.pinterest.com",
    "demdex.net",
    "doubleclick.net",
    "doubleverify.com",
    "emetriq.de",
    "everesttech.net",
    "exelator.com",
    "fullstory.com",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "googletagservices.com",
    "hotjar.com",
    "indexww.com",
    "ioam.de",
    "krxd.net",
    "lijit.com",
    "mathtag.com",
    "mc.yandex.ru",
    "media.net",
    "mixpanel.com",
    "moatads.com",
    "nr-data.net",
    "omtrdc.net",
    "openx.net",
    "outbrain.com",
    "plista.com",
    "pubmatic.com",
    "px.ads.linkedin.com",
    "quantserve.com",
    "rlcdn.com",
    "rubiconproject.com",
    "sc-static.net",
    "scorecardresearch.com",
    "sharethrough.com",
    "smartadserver.com",
    "sovrn.com",
    "taboola.com",
    "tapad.com",
    "teads.tv",
    "tr.snapchat.com",
    "yieldlab.net",
    "yieldmo.com",
    "zedo.com",
];

fn within(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

fn ad_domain(host: &str) -> Option<&'static str> {
    ADS.iter().copied().find(|d| within(host, d))
}

pub fn blocked(request: &str, page: &str, kind: Kind, lean: bool) -> bool {
    if kind == Kind::Page || !request.starts_with("http") {
        return false;
    }
    if lean && matches!(kind, Kind::Image | Kind::Font | Kind::Media) {
        return true;
    }
    ad_domain(&host(request)).is_some_and(|d| !within(&host(page), d))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://news.example.com/story";

    #[test]
    fn ads_and_trackers_are_blocked_on_other_sites() {
        assert!(blocked("https://stats.g.doubleclick.net/collect", PAGE, Kind::Other, false));
        assert!(blocked("https://www.google-analytics.com/analytics.js", PAGE, Kind::Other, false));
        assert!(!blocked("https://cdn.example.com/app.js", PAGE, Kind::Other, false));
        assert!(!blocked("https://notdoubleclick.net/x.js", PAGE, Kind::Other, false));
    }

    #[test]
    fn a_tracker_site_itself_still_opens() {
        assert!(!blocked("https://hotjar.com/", PAGE, Kind::Page, true));
        assert!(!blocked("https://static.hotjar.com/app.js", "https://www.hotjar.com/pricing", Kind::Other, false));
    }

    #[test]
    fn lean_mode_skips_pictures_fonts_and_media_only() {
        assert!(blocked("https://cdn.example.com/a.png", PAGE, Kind::Image, true));
        assert!(blocked("https://cdn.example.com/a.woff2", PAGE, Kind::Font, true));
        assert!(!blocked("https://cdn.example.com/a.png", PAGE, Kind::Image, false));
        assert!(!blocked("data:image/png;base64,AAAA", PAGE, Kind::Image, true));
        assert!(!blocked("https://cdn.example.com/app.css", PAGE, Kind::Other, true));
    }
}
