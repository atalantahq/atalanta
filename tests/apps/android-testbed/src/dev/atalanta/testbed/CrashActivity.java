// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class CrashActivity extends Activity {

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
        text.setText("Crash");
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        Button crash = new Button(this);
        crash.setId(R.id.crash_button);
        crash.setText("Crash");
        layout.addView(crash);

        crash.setOnClickListener(v -> {
            throw new RuntimeException("testbed crash");
        });

        scroll.addView(layout);
        setContentView(scroll);
    }
}
