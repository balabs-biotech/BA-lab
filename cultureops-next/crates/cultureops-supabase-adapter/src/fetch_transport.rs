//! Browser-native asynchronous Fetch transport for authenticated Supabase RPC calls.
//!
//! This module is compiled only for wasm32 targets. It never blocks the browser
//! event loop and sends only the publishable key and the caller's user token.

use crate::SupabaseRpcTransport;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestInit, RequestMode, Response};

#[derive(Clone, Copy, Debug, Default)]
pub struct FetchSupabaseRpcTransport;

impl SupabaseRpcTransport for FetchSupabaseRpcTransport {
    type Error = String;

    async fn post_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
        body: &str,
    ) -> Result<(u16, String), Self::Error> {
        if url.trim().is_empty()
            || publishable_key.trim().is_empty()
            || access_token.trim().is_empty()
        {
            return Err(
                "Supabase Fetch requires URL, publishable key and user access token".into(),
            );
        }

        let init = RequestInit::new();
        init.set_method("POST");
        init.set_mode(RequestMode::Cors);
        init.set_body(&JsValue::from_str(body));

        let request = Request::new_with_str_and_init(url, &init).map_err(js_error)?;
        request
            .headers()
            .set("apikey", publishable_key)
            .map_err(js_error)?;
        request
            .headers()
            .set("Authorization", &format!("Bearer {access_token}"))
            .map_err(js_error)?;
        request
            .headers()
            .set("Content-Type", "application/json")
            .map_err(js_error)?;
        request
            .headers()
            .set("Accept", "application/json")
            .map_err(js_error)?;

        let window = web_sys::window().ok_or_else(|| "browser window is unavailable".to_owned())?;
        let response_value = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(js_error)?;
        let response: Response = response_value
            .dyn_into()
            .map_err(|_| "Fetch returned a non-Response value".to_owned())?;
        let status = response.status();

        let body_promise = response.text().map_err(js_error)?;
        let body_value = JsFuture::from(body_promise).await.map_err(js_error)?;
        let response_body = body_value
            .as_string()
            .ok_or_else(|| "Fetch response body was not text".to_owned())?;

        Ok((status, response_body))
    }
}

impl crate::SupabaseAsyncRestTransport for FetchSupabaseRpcTransport {
    type Error = String;

    async fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error> {
        if url.trim().is_empty()
            || publishable_key.trim().is_empty()
            || access_token.trim().is_empty()
        {
            return Err(
                "Supabase Fetch requires URL, publishable key and user access token".into(),
            );
        }

        let init = RequestInit::new();
        init.set_method("GET");
        init.set_mode(RequestMode::Cors);

        let request = Request::new_with_str_and_init(url, &init).map_err(js_error)?;
        request
            .headers()
            .set("apikey", publishable_key)
            .map_err(js_error)?;
        request
            .headers()
            .set("Authorization", &format!("Bearer {access_token}"))
            .map_err(js_error)?;
        request
            .headers()
            .set("Accept", "application/json")
            .map_err(js_error)?;

        let window = web_sys::window().ok_or_else(|| "browser window is unavailable".to_owned())?;
        let response_value = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(js_error)?;
        let response: Response = response_value
            .dyn_into()
            .map_err(|_| "Fetch returned a non-Response value".to_owned())?;
        let status = response.status();
        let body_promise = response.text().map_err(js_error)?;
        let body_value = JsFuture::from(body_promise).await.map_err(js_error)?;
        let response_body = body_value
            .as_string()
            .ok_or_else(|| "Fetch response body was not text".to_owned())?;
        Ok((status, response_body))
    }
}

fn js_error(value: JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| format!("browser Fetch failed: {value:?}"))
}
