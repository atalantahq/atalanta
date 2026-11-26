// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct ListView: View {
    let rows = Array(1...100)

    var body: some View {
        List(rows, id: \.self) { n in
            NavigationLink("Row \(n)", destination: DetailView(n: n))
                .accessibilityIdentifier("row_\(n)")
        }
        .navigationTitle("List")
    }
}

struct DetailView: View {
    let n: Int

    var body: some View {
        Text("Detail \(n)")
            .accessibilityIdentifier("detail_\(n)")
            .navigationTitle("Detail \(n)")
    }
}
