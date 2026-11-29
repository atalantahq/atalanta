// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct NetworkView: View {
    @State private var result: String? = nil

    var body: some View {
        VStack(spacing: 16) {
            Button("Fetch") {
                fetch()
            }
            .accessibilityIdentifier("fetch_button")
            Text("url=\(UserDefaults.standard.string(forKey: "fetchURL") ?? "default")")
                .accessibilityIdentifier("fetch_url")
            if let result {
                Text(result)
                    .accessibilityIdentifier("fetch_result")
            }
        }
        .padding()
        .navigationTitle("Network")
    }

    private func fetch() {
        let urlString = UserDefaults.standard.string(forKey: "fetchURL") ?? "https://example.com"
        guard let url = URL(string: urlString) else {
            result = "error=invalid URL"
            return
        }
        var request = URLRequest(url: url)
        request.timeoutInterval = 15
        URLSession.shared.dataTask(with: request) { _, response, error in
            if let error = error {
                DispatchQueue.main.async {
                    result = "error=\(error.localizedDescription)"
                }
                return
            }
            if let http = response as? HTTPURLResponse {
                DispatchQueue.main.async {
                    result = "status=\(http.statusCode)"
                }
            } else {
                DispatchQueue.main.async {
                    result = "status=unknown"
                }
            }
        }.resume()
    }
}
