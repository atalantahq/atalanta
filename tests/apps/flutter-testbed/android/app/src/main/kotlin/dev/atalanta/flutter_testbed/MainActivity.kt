package dev.atalanta.flutter_testbed

import android.os.Bundle
import com.atalanta.sync.AtalantaSyncProbe
import io.flutter.embedding.android.FlutterActivity

class MainActivity : FlutterActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (BuildConfig.DEBUG) {
            AtalantaSyncProbe.start(this)
        }
    }
}
