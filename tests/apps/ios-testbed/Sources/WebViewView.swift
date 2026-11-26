// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI
import WebKit

final class NeverSchemeHandler: NSObject, WKURLSchemeHandler {
    func webView(_ webView: WKWebView, start urlSchemeTask: WKURLSchemeTask) {
        let response = URLResponse(
            url: urlSchemeTask.request.url!,
            mimeType: "image/png",
            expectedContentLength: 0,
            textEncodingName: nil
        )
        urlSchemeTask.didReceive(response)
        // Never send data or finish: the page keeps loading forever.
    }

    func webView(_ webView: WKWebView, stop urlSchemeTask: WKURLSchemeTask) {}
}

struct WebViewView: View {
    @State private var isLoading = true

    var body: some View {
        VStack(spacing: 0) {
            if isLoading {
                ProgressView()
            }
            Text(isLoading ? "loading=true" : "loading=false")
                .accessibilityIdentifier("web_loading")
            WebView(isLoading: $isLoading)
            NavigationLink(
                "Continue",
                destination: Text("Past the web view")
                    .accessibilityIdentifier("web_done")
            )
            .accessibilityIdentifier("web_continue")
        }
        .navigationTitle("WebView")
    }
}

struct WebView: UIViewRepresentable {
    @Binding var isLoading: Bool

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(NeverSchemeHandler(), forURLScheme: "never")
        let webView = WKWebView(frame: .zero, configuration: config)
        webView.navigationDelegate = context.coordinator
        webView.loadHTMLString(
            """
            <!DOCTYPE html>
            <html>
            <head><meta name="viewport" content="width=device-width"></head>
            <body style="font-size: 44px;">
            <h1>Web page text</h1>
            <button id="web_button">Web button</button>
            <img src="never://host/slow.png">
            <script>
              document.getElementById('web_button').onclick = function() {
                document.body.innerText = "Web clicked";
              };
            </script>
            </body>
            </html>
            """,
            baseURL: URL(string: "never://host/")
        )
        context.coordinator.observeLoading(on: webView)
        return webView
    }

    func updateUIView(_ uiView: WKWebView, context: Context) {}

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        let parent: WebView
        private var observation: NSKeyValueObservation?

        init(_ parent: WebView) {
            self.parent = parent
        }

        func observeLoading(on webView: WKWebView) {
            observation = webView.observe(\.isLoading, options: .new) { webView, _ in
                self.parent.isLoading = webView.isLoading
            }
        }
    }
}
