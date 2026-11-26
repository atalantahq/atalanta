// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class DetailActivity extends Activity {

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

        Bundle extras = getIntent().getExtras();
        int row = extras == null ? 0 : extras.getInt("row", 0);

        TextView text = new TextView(this);
        text.setText("Detail of row " + row);
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        scroll.addView(layout);
        setContentView(scroll);
    }
}
