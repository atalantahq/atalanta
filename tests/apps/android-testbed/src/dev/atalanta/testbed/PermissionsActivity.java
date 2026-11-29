// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class PermissionsActivity extends Activity {

    private static final int REQ_LOCATION = 1;

    private TextView status;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        render();
    }

    private void render() {
        ScrollView scroll = new ScrollView(this);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(32, 32, 32, 32);
        layout.setGravity(Gravity.START);

        TextView text = new TextView(this);
        text.setText("Permissions");
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        status = new TextView(this);
        status.setId(R.id.location_status);
        status.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        updateStatus();
        layout.addView(status);

        Button ask = new Button(this);
        ask.setId(R.id.ask_location);
        ask.setText("Ask location");
        layout.addView(ask);

        ask.setOnClickListener(v -> requestPermissions(
                new String[]{android.Manifest.permission.ACCESS_FINE_LOCATION}, REQ_LOCATION));

        scroll.addView(layout);
        setContentView(scroll);
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        if (requestCode == REQ_LOCATION) {
            boolean granted = results.length > 0
                    && results[0] == PackageManager.PERMISSION_GRANTED;
            status.setText(granted ? "Location granted" : "Location denied");
        }
    }

    private void updateStatus() {
        int state = checkSelfPermission(android.Manifest.permission.ACCESS_FINE_LOCATION);
        status.setText(state == PackageManager.PERMISSION_GRANTED
                ? "Location granted" : "Location not granted");
    }
}
