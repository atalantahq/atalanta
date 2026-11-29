// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct SheetView: View {
    @State private var showingSheet: Bool = false
    @State private var showingAlert: Bool = false

    var body: some View {
        VStack(spacing: 16) {
            Button("Show sheet") {
                showingSheet = true
            }
            .accessibilityIdentifier("show_sheet")
            Button("Show alert") {
                showingAlert = true
            }
            .accessibilityIdentifier("show_alert")
        }
        .padding()
        .navigationTitle("Sheet")
        .sheet(isPresented: $showingSheet) {
            SheetContentView()
        }
        .alert("Heads up", isPresented: $showingAlert) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("This is an alert.")
        }
    }
}

struct SheetContentView: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 16) {
            Text("Sheet content")
            Button("Close") {
                dismiss()
            }
            .accessibilityIdentifier("close_sheet")
        }
        .padding()
    }
}
