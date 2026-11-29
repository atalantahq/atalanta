// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class FormActivity extends Activity {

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

        TextView nameLabel = new TextView(this);
        nameLabel.setText("Name");
        nameLabel.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(nameLabel);

        EditText nameField = new EditText(this);
        nameField.setId(R.id.name_field);
        nameField.setHint("your name");
        layout.addView(nameField);

        TextView pwLabel = new TextView(this);
        pwLabel.setText("Password");
        pwLabel.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(pwLabel);

        EditText pwField = new EditText(this);
        pwField.setId(R.id.password_field);
        pwField.setHint("password");
        pwField.setInputType(android.text.InputType.TYPE_CLASS_TEXT
                | android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
        layout.addView(pwField);

        CheckBox agree = new CheckBox(this);
        agree.setId(R.id.agree_toggle);
        agree.setText("I agree");
        layout.addView(agree);

        Button submit = new Button(this);
        submit.setId(R.id.submit_button);
        submit.setText("Submit");
        layout.addView(submit);

        TextView greeting = new TextView(this);
        greeting.setId(R.id.greeting);
        greeting.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(greeting);

        submit.setOnClickListener(v -> {
            String name = nameField.getText().toString();
            boolean agreed = agree.isChecked();
            if (agreed && !name.isEmpty()) {
                greeting.setText("Hello, " + name);
            } else {
                greeting.setText("Please enter your name and agree.");
            }
        });

        scroll.addView(layout);
        setContentView(scroll);
    }
}
