// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class ListActivity extends Activity {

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

        TextView title = new TextView(this);
        title.setText("List (100 rows)");
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(title);

        for (int i = 1; i <= 100; i++) {
            Button row = new Button(this);
            row.setId(2000 + i);
            row.setText("Row " + i);
            final int rowNum = i;
            row.setOnClickListener(v -> {
                Intent intent = new Intent(ListActivity.this, DetailActivity.class);
                intent.putExtra("row", rowNum);
                startActivity(intent);
            });
            layout.addView(row);
        }

        scroll.addView(layout);
        setContentView(scroll);
    }
}
