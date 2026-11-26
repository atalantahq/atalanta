// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

import SwiftUI
import CoreLocation

final class LocationManager: NSObject, ObservableObject, CLLocationManagerDelegate {
    let manager = CLLocationManager()
    @Published var status: String = "notDetermined"

    override init() {
        super.init()
        manager.delegate = self
    }

    func ask() {
        manager.requestWhenInUseAuthorization()
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        status = authorizationStatusName(manager.authorizationStatus)
    }

    func locationManager(_ manager: CLLocationManager, didChangeAuthorization status: CLAuthorizationStatus) {
        self.status = authorizationStatusName(status)
    }

    private func authorizationStatusName(_ status: CLAuthorizationStatus) -> String {
        switch status {
        case .notDetermined: return "notDetermined"
        case .restricted: return "restricted"
        case .denied: return "denied"
        case .authorizedAlways: return "authorizedAlways"
        case .authorizedWhenInUse: return "authorizedWhenInUse"
        @unknown default: return "unknown"
        }
    }
}

struct PermissionsView: View {
    @StateObject private var location = LocationManager()

    var body: some View {
        VStack(spacing: 16) {
            Button("Ask location") {
                location.ask()
            }
            .accessibilityIdentifier("ask_location")
            Text(location.status)
                .accessibilityIdentifier("location_status")
        }
        .padding()
        .navigationTitle("Permissions")
    }
}
