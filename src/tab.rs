// One web view per tab.

/// Make a web view for one tab, using the given session and content manager.
pub fn create_webview(
    session: &webkit::NetworkSession,
    content_manager: &webkit::UserContentManager,
) -> webkit::WebView {
    let settings = webkit::Settings::new();
    // Many search engines show a CAPTCHA to the default WebKit user agent.
    // Report a common desktop browser so search pages open without one.
    settings.set_user_agent(Some(
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    ));
    webkit::WebView::builder()
        .network_session(session)
        .user_content_manager(content_manager)
        .settings(&settings)
        .build()
}
