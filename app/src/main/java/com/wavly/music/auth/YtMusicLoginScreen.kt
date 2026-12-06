package com.wavly.music.auth

import android.annotation.SuppressLint
import android.net.Uri
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import com.wavly.music.data.DebugLog as Log
import com.wavly.music.data.web.QuietWebChromeClient
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject

private const val MUSIC_ORIGIN = "https://music.youtube.com"
private const val ACCOUNTS_ORIGIN = "https://accounts.google.com"

private const val LOGIN_URL =
    "https://accounts.google.com/ServiceLogin" +
        "?ltmpl=music&service=youtube&prompt=select_account" +
        "&continue=https%3A%2F%2Fmusic.youtube.com%2F"

private fun loginUrlFor(emailHint: String?): String {
    val hint = emailHint?.trim()?.takeIf { it.isNotEmpty() }
    return if (hint != null) {
        val encoded = Uri.encode(hint)
        "https://accounts.google.com/ServiceLogin" +
            "?ltmpl=music&service=youtube&Email=$encoded&login_hint=$encoded" +
            "&continue=https%3A%2F%2Fmusic.youtube.com%2F"
    } else {
        LOGIN_URL
    }
}

private const val TAG = "Wavly"

/**
 * Streamlined in-app Google sign-in for YouTube Music.
 *
 * When the user selects an existing Google account from Android's native account picker
 * ([loginHintEmail]), this screen passes both `Email`/`login_hint` and auto-fills/submits
 * Google's identifier input so users never have to retype their email address, enables
 * Android Autofill/Password Manager/Passkey prompts, and automatically completes sign-in
 * once Google redirects back to `music.youtube.com`.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun YtMusicLoginScreen(
    mode: WebSessionMode,
    /** Cookie snapshot to install before opening an existing account's channel picker. */
    initialCookie: String? = null,
    /** Optional Google account selected from the device's native Android Account Picker. */
    loginHintEmail: String? = null,
    onCaptured: (CapturedSession) -> Unit,
    modifier: Modifier = Modifier,
    /**
     * Raise to take the session from the page as it stands. Ignored at its
     * initial value, so arriving on the screen doesn't capture anything.
     */
    captureRequest: Int = 0,
    /** Told when a capture was asked for and there was no session to take. */
    onCaptureUnavailable: () -> Unit = {},
    /** True once a signed-in YouTube Music page is available for confirmation. */
    onPageReady: (Boolean) -> Unit = {},
    /** For a host that needs the WebView set up differently — the TV app, for its remote. */
    configureWebView: (WebView) -> Unit = {},
) {
    var webView by remember { mutableStateOf<WebView?>(null) }
    val currentOnCaptured by rememberUpdatedState(onCaptured)
    val currentOnUnavailable by rememberUpdatedState(onCaptureUnavailable)
    val currentOnPageReady by rememberUpdatedState(onPageReady)

    LaunchedEffect(captureRequest) {
        if (captureRequest == 0) return@LaunchedEffect
        val view = webView
        if (view == null) currentOnUnavailable()
        else captureFrom(view, currentOnCaptured, currentOnUnavailable)
    }

    AndroidView(
        modifier = modifier.fillMaxSize(),
        factory = { context ->
            if (mode == WebSessionMode.SIGN_IN) {
                BrowserSession.clearGoogleCookies()
            } else initialCookie?.let(BrowserSession::installGoogleCookies)

            var emailAutoSubmitted = false
            var autoCaptureStarted = false

            WebView(context).apply {
                layoutParams = ViewGroup.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                )
                importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_YES
                val cm = CookieManager.getInstance()
                cm.setAcceptCookie(true)
                cm.setAcceptThirdPartyCookies(this, true)

                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                settings.databaseEnabled = true
                // Use Mobile Chrome UA without WebView `; wv)` marker so Google unlocks
                // Passkey / Password Manager 1-tap login instead of flagging an embedded WebView.
                settings.userAgentString = browserUserAgent(settings.userAgentString)
                webChromeClient = QuietWebChromeClient()
                configureWebView(this)

                webViewClient = object : WebViewClient() {
                    override fun onPageFinished(view: WebView?, url: String?) {
                        val safeView = view ?: return
                        val currentUrl = url.orEmpty()

                        // Auto-fill and advance Google's email identifier page when the user
                        // already picked their Gmail from Android's system Account Picker.
                        val hint = loginHintEmail?.trim()
                        if (
                            mode == WebSessionMode.SIGN_IN &&
                            !emailAutoSubmitted &&
                            !hint.isNullOrEmpty() &&
                            currentUrl.startsWith(ACCOUNTS_ORIGIN) &&
                            (currentUrl.contains("/identifier") || currentUrl.contains("ServiceLogin"))
                        ) {
                            val escaped = JsonPrimitive(hint).toString()
                            val fillScript = """
                                (function() {
                                  var input = document.querySelector('input[type="email"], #identifierId');
                                  if (!input || input.offsetParent === null) return false;
                                  var setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
                                  setter.call(input, $escaped);
                                  input.dispatchEvent(new Event('input', { bubbles: true }));
                                  input.dispatchEvent(new Event('change', { bubbles: true }));
                                  setTimeout(function() {
                                    var nextBtn = document.querySelector('#identifierNext button, #identifierNext, button[jsname="LgbsSe"]');
                                    if (nextBtn) nextBtn.click();
                                  }, 180);
                                  return true;
                                })();
                            """.trimIndent()
                            safeView.evaluateJavascript(fillScript) { res ->
                                if (res == "true") emailAutoSubmitted = true
                            }
                        }

                        val atMusic = currentUrl.startsWith(MUSIC_ORIGIN)
                        currentOnPageReady(atMusic)

                        // Auto-complete sign-in smoothly once Google lands back on music.youtube.com
                        // with a valid SAPISID cookie, so users don't get stuck hunting for a Confirm button.
                        if (mode == WebSessionMode.SIGN_IN && atMusic && !autoCaptureStarted) {
                            val cookies = CookieManager.getInstance().getCookie(MUSIC_ORIGIN)
                            if (cookies != null && AuthStore.hasApiSid(cookies)) {
                                autoCaptureStarted = true
                                safeView.postDelayed({
                                    captureFrom(
                                        view = safeView,
                                        onCaptured = currentOnCaptured,
                                        onUnavailable = {
                                            // Keep manual confirmation button active if page was still settling.
                                            autoCaptureStarted = false
                                        },
                                    )
                                }, 850L)
                            }
                        }
                    }
                }

                webView = this
                loadUrl(if (mode == WebSessionMode.SIGN_IN) loginUrlFor(loginHintEmail) else "$MUSIC_ORIGIN/")
            }
        },
    )
}

/**
 * Takes the session from [view], if it is holding one.
 */
private fun captureFrom(
    view: WebView,
    onCaptured: (CapturedSession) -> Unit,
    onUnavailable: () -> Unit,
) {
    val cookies = CookieManager.getInstance().getCookie(MUSIC_ORIGIN)
    if (cookies == null || !AuthStore.hasApiSid(cookies)) {
        onUnavailable()
        return
    }
    CookieManager.getInstance().flush()

    view.evaluateJavascript(YTCFG_PROBE) { raw ->
        val config = raw.parseConfig()
        val loggedIn = config?.get("loggedIn").let {
            it is JsonPrimitive && it.content == "true"
        }
        if (config == null || !loggedIn) {
            Log.w(TAG, "confirmation requested before the page exposed a signed-in identity")
            onUnavailable()
            return@evaluateJavascript
        }
        val pageId = config.string("pageId")
        onCaptured(
            CapturedSession(
                cookie = cookies,
                dataSyncId = pageId ?: normalizeDataSyncId(config.string("dataSyncId")),
                pageId = pageId,
                authUser = config.string("authUser"),
                visitorData = config.string("visitorData"),
                clientVersion = config.string("clientVersion"),
                loggedIn = true,
            ),
        )
    }
}

private const val YTCFG_PROBE = """
(function () {
  try {
    if (!window.ytcfg || !window.ytcfg.get) return null;
    var get = function (key) {
      var value = window.ytcfg.get(key);
      return (value === undefined || value === null || value === '') ? null : String(value);
    };
    return {
      loggedIn: String(!!window.ytcfg.get('LOGGED_IN')),
      pageId: get('DELEGATED_SESSION_ID'),
      dataSyncId: get('DATASYNC_ID'),
      authUser: get('SESSION_INDEX'),
      visitorData: get('VISITOR_DATA'),
      clientVersion: get('INNERTUBE_CLIENT_VERSION')
    };
  } catch (e) {
    return null;
  }
})()
"""

private val json = Json { ignoreUnknownKeys = true }

private fun String?.parseConfig(): JsonObject? =
    this?.let { runCatching { json.parseToJsonElement(it).jsonObject }.getOrNull() }

private fun JsonObject.string(key: String): String? =
    (this[key] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
