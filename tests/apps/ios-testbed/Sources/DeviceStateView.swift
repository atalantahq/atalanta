// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import CoreLocation
import SwiftUI
import UserNotifications

final class PositionReader: NSObject, ObservableObject, CLLocationManagerDelegate {
    let manager = CLLocationManager()
    @Published var text = "none"

    override init() {
        super.init()
        manager.delegate = self
    }

    func read() {
        manager.requestWhenInUseAuthorization()
        manager.startUpdatingLocation()
    }

    func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let c = locations.last?.coordinate else { return }
        text = String(format: "%.4f,%.4f", c.latitude, c.longitude)
    }

    // kCLErrorLocationUnknown only means no fix yet; updates keep coming.
    func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        if (error as? CLError)?.code != .locationUnknown {
            text = "error=\(error.localizedDescription)"
        }
    }
}

final class PushInbox: NSObject, ObservableObject, UNUserNotificationCenterDelegate {
    static let shared = PushInbox()
    @Published var last = "none"

    func ask() {
        UNUserNotificationCenter.current().delegate = self
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        let title = notification.request.content.title
        DispatchQueue.main.async { self.last = title }
        completionHandler([.banner])
    }
}

struct DeviceStateView: View {
    @Environment(\.colorScheme) private var scheme
    @StateObject private var position = PositionReader()
    @ObservedObject private var push = PushInbox.shared
    @State private var file = "none"

    private var documents: URL {
        FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    }

    var body: some View {
        GeometryReader { geo in
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(scheme == .dark ? "dark" : "light")
                        .accessibilityIdentifier("appearance_value")
                    Text(Locale.preferredLanguages.first ?? "none")
                        .accessibilityIdentifier("locale_value")
                    Text(geo.size.width > geo.size.height ? "landscape" : "portrait")
                        .accessibilityIdentifier("orientation_value")
                    Button("Read location") { position.read() }
                        .accessibilityIdentifier("read_location")
                    Text(position.text)
                        .accessibilityIdentifier("location_value")
                    Button("Copy to clipboard") { UIPasteboard.general.string = "from-app" }
                        .accessibilityIdentifier("copy_button")
                    Button("Allow notifications") { push.ask() }
                        .accessibilityIdentifier("ask_notifications")
                    Text(push.last)
                        .accessibilityIdentifier("push_value")
                    Button("Write file") {
                        try? "written-by-app".write(
                            to: documents.appendingPathComponent("from-app.txt"), atomically: true, encoding: .utf8)
                    }
                    .accessibilityIdentifier("write_file")
                    Button("Read file") {
                        file = (try? String(contentsOf: documents.appendingPathComponent("pushed.txt"))) ?? "missing"
                    }
                    .accessibilityIdentifier("read_file")
                    Text(file)
                        .accessibilityIdentifier("file_value")
                }
                .padding()
            }
        }
        .navigationTitle("Device")
    }
}
