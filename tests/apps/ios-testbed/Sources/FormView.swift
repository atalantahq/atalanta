// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct FormView: View {
    @State private var name: String = ""
    @State private var password: String = ""
    @State private var agree: Bool = false
    @State private var greeting: String? = nil

    var body: some View {
        VStack(spacing: 16) {
            TextField("Name", text: $name)
                .accessibilityIdentifier("name_field")
                .textFieldStyle(.roundedBorder)
            SecureField("Password", text: $password)
                .accessibilityIdentifier("password_field")
                .textFieldStyle(.roundedBorder)
            Toggle("I agree", isOn: $agree)
                .accessibilityIdentifier("agree_toggle")
            Button("Submit") {
                greeting = "Hello, \(name)"
            }
            .accessibilityIdentifier("submit_button")
            if let greeting {
                Text(greeting)
                    .accessibilityIdentifier("greeting")
            }
        }
        .padding()
        .navigationTitle("Form")
    }
}
