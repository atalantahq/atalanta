// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.Bundle;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.Locale;

public class LocationActivity extends Activity {

    private static final int REQ_LOCATION = 2;

    private LocationManager locationManager;
    private TextView locationText;
    private boolean listening;

    private final LocationListener listener = new LocationListener() {
        @Override
        public void onLocationChanged(Location location) {
            show(location);
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        locationManager = (LocationManager) getSystemService(Context.LOCATION_SERVICE);
        render();
    }

    private void render() {
        ScrollView scroll = new ScrollView(this);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(32, 32, 32, 32);
        layout.setGravity(Gravity.START);

        TextView text = new TextView(this);
        text.setText("Location");
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        locationText = new TextView(this);
        locationText.setId(R.id.location_text);
        locationText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        locationText.setText("waiting");
        layout.addView(locationText);

        scroll.addView(layout);
        setContentView(scroll);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (checkSelfPermission(android.Manifest.permission.ACCESS_FINE_LOCATION)
                != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(
                    new String[]{android.Manifest.permission.ACCESS_FINE_LOCATION}, REQ_LOCATION);
            locationText.setText("no permission");
            return;
        }
        startListening();
    }

    @Override
    protected void onPause() {
        super.onPause();
        stopListening();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        if (requestCode == REQ_LOCATION) {
            boolean granted = results.length > 0
                    && results[0] == PackageManager.PERMISSION_GRANTED;
            locationText.setText(granted ? "waiting" : "no permission");
            if (granted) {
                startListening();
            }
        }
    }

    private void startListening() {
        if (listening) {
            return;
        }
        try {
            Location last = locationManager.getLastKnownLocation(LocationManager.GPS_PROVIDER);
            if (last != null) {
                show(last);
            }
            locationManager.requestLocationUpdates(
                    LocationManager.GPS_PROVIDER, 0, 0, listener, Looper.getMainLooper());
            listening = true;
        } catch (SecurityException e) {
            locationText.setText("no permission");
        }
    }

    private void stopListening() {
        if (!listening) {
            return;
        }
        locationManager.removeUpdates(listener);
        listening = false;
    }

    private void show(Location location) {
        locationText.setText(String.format(Locale.US, "lat=%.4f lon=%.4f",
                location.getLatitude(), location.getLongitude()));
    }
}
