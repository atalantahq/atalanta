// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

package dev.atalanta.testbed;

import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.net.HttpURLConnection;
import java.net.URL;

public class NetworkActivity extends Activity {

    private TextView result;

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
        text.setText("Network fetch");
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(text);

        Button fetch = new Button(this);
        fetch.setId(R.id.fetch_button);
        fetch.setText("Fetch");
        layout.addView(fetch);

        result = new TextView(this);
        result.setId(R.id.fetch_result);
        result.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        layout.addView(result);

        fetch.setOnClickListener(v -> new Thread(() -> {
            String url = getIntent().getStringExtra("fetchURL");
            if (url == null || url.isEmpty()) {
                url = "https://example.com";
            }
            String body = fetchUrl(url);
            new Handler(Looper.getMainLooper()).post(() -> result.setText(body));
        }).start());

        scroll.addView(layout);
        setContentView(scroll);
    }

    private String fetchUrl(String urlSpec) {
        HttpURLConnection conn = null;
        try {
            URL url = new URL(urlSpec);
            conn = (HttpURLConnection) url.openConnection();
            conn.setConnectTimeout(8000);
            conn.setReadTimeout(8000);
            conn.setRequestMethod("GET");
            int code = conn.getResponseCode();
            return "status=" + code;
        } catch (Exception e) {
            return "error=" + e.getMessage();
        } finally {
            if (conn != null) {
                conn.disconnect();
            }
        }
    }

}
