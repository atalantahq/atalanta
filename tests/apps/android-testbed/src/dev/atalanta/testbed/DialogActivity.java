// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class DialogActivity extends Activity {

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
        text.setText("App dialog");
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        Button show = new Button(this);
        show.setId(R.id.show_dialog);
        show.setText("Show dialog");
        layout.addView(show);

        show.setOnClickListener(v -> new AlertDialog.Builder(this)
                .setTitle("Test dialog")
                .setMessage("Dismiss me")
                .setPositiveButton("OK", null)
                .setCancelable(false)
                .show());

        scroll.addView(layout);
        setContentView(scroll);
    }
}
