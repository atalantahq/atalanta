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
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class HomeActivity extends Activity {

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        render();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        render();
    }

    private void render() {
        boolean twoPane = getResources().getConfiguration().smallestScreenWidthDp >= 600;

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(twoPane ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        root.setPadding(32, 32, 32, 32);
        root.setGravity(Gravity.START | Gravity.TOP);

        LinearLayout listPane = new LinearLayout(this);
        listPane.setOrientation(LinearLayout.VERTICAL);
        listPane.setGravity(Gravity.START | Gravity.TOP);
        if (twoPane) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0,
                    LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
            listPane.setLayoutParams(lp);
        }

        TextView title = new TextView(this);
        title.setText("Atalanta Testbed");
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 20);
        listPane.addView(title);

        String[] screens = {
            "Form", "List", "Dialog", "Spinner",
            "Permissions", "Network", "Crash", "WebView", "Location"
        };
        Class<?>[] classes = {
            FormActivity.class, ListActivity.class, DialogActivity.class,
            SpinnerActivity.class, PermissionsActivity.class,
            NetworkActivity.class, CrashActivity.class, WebViewActivity.class,
            LocationActivity.class
        };
        for (int i = 0; i < screens.length; i++) {
            Button b = new Button(this);
            b.setText(screens[i]);
            b.setId(1000 + i);
            final Class<?> cls = classes[i];
            b.setOnClickListener(v -> {
                Intent intent = new Intent(HomeActivity.this, cls);
                startActivity(intent);
            });
            listPane.addView(b);
        }

        root.addView(listPane);

        if (twoPane) {
            // Right pane: the Form, side by side with the home list.
            FormPane form = new FormPane(this);
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0,
                    LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
            form.setLayoutParams(lp);
            root.addView(form);
        }

        setContentView(root);
    }

    /** A small form shown in the right pane of the two-pane layout. */
    private static class FormPane extends LinearLayout {
        public FormPane(Activity activity) {
            super(activity);
            setOrientation(VERTICAL);
            setPadding(32, 32, 32, 32);

            TextView label = new TextView(activity);
            label.setText("Form (two-pane)");
            label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
            addView(label);

            EditText name = new EditText(activity);
            name.setId(activity.getResources().getIdentifier("name_field", "id",
                    activity.getPackageName()));
            name.setHint("your name");
            addView(name);

            CheckBox agree = new CheckBox(activity);
            agree.setId(activity.getResources().getIdentifier("agree_toggle", "id",
                    activity.getPackageName()));
            agree.setText("I agree");
            addView(agree);

            Button submit = new Button(activity);
            submit.setId(activity.getResources().getIdentifier("submit_button", "id",
                    activity.getPackageName()));
            submit.setText("Submit");
            addView(submit);

            TextView greeting = new TextView(activity);
            greeting.setId(activity.getResources().getIdentifier("greeting", "id",
                    activity.getPackageName()));
            greeting.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
            addView(greeting);

            submit.setOnClickListener(v -> {
                String n = name.getText().toString();
                if (agree.isChecked() && !n.isEmpty()) {
                    greeting.setText("Hello, " + n);
                } else {
                    greeting.setText("Please enter your name and agree.");
                }
            });
        }
    }
}
