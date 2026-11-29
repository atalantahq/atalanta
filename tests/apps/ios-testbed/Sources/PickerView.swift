// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI

struct PickerView: View {
    let fruits = ["Apple", "Banana", "Cherry", "Durian", "Elderberry"]
    @State private var selected: String = "Apple"

    var body: some View {
        VStack(spacing: 16) {
            Picker("Fruit", selection: $selected) {
                ForEach(fruits, id: \.self) { fruit in
                    Text(fruit).tag(fruit)
                }
            }
            .accessibilityIdentifier("fruit_picker")
            .pickerStyle(.wheel)
            .frame(height: 150)

            Text("Picked: \(selected)")
                .accessibilityIdentifier("picked")
        }
        .padding()
        .navigationTitle("Picker")
    }
}
