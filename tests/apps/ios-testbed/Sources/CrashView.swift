// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct CrashView: View {
    var body: some View {
        VStack(spacing: 16) {
            Button("Crash now") {
                fatalError("atalanta testbed crash")
            }
            .accessibilityIdentifier("crash_button")
        }
        .padding()
        .navigationTitle("Crash")
    }
}
