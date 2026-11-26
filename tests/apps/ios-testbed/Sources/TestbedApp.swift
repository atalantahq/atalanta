// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import AtalantaSyncProbe
import SwiftUI

@main
struct TestbedApp: App {
    init() {
        AtalantaSyncProbe.start()
    }

    var body: some Scene {
        WindowGroup {
            HomeView()
        }
    }
}

struct MenuItem: Identifiable {
    let id = UUID()
    let title: String
    let destination: AnyView
}

struct HomeView: View {
    let items: [MenuItem] = [
        MenuItem(title: "Form", destination: AnyView(FormView())),
        MenuItem(title: "List", destination: AnyView(ListView())),
        MenuItem(title: "Sheet", destination: AnyView(SheetView())),
        MenuItem(title: "Picker", destination: AnyView(PickerView())),
        MenuItem(title: "Permissions", destination: AnyView(PermissionsView())),
        MenuItem(title: "Network", destination: AnyView(NetworkView())),
        MenuItem(title: "WebView", destination: AnyView(WebViewView())),
        MenuItem(title: "Device", destination: AnyView(DeviceStateView())),
        MenuItem(title: "Crash", destination: AnyView(CrashView())),
    ]

    var body: some View {
        NavigationView {
            List(items) { item in
                NavigationLink(item.title, destination: item.destination)
                    .accessibilityIdentifier("menu.\(item.title)")
            }
            .navigationTitle("Atalanta Testbed")
        }
    }
}
