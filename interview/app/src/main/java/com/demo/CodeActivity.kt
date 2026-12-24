package com.demo

import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.text.Spannable
import android.text.SpannableString
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.widget.HorizontalScrollView
import android.widget.ScrollView
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

private const val KOTLIN = "abstract|as|break|by|class|companion|const|constructor|continue|data|do|else|enum|false|finally|for|fun|if|import|in|init|inline|inner|interface|internal|is|lateinit|null|object|open|operator|override|package|private|protected|return|sealed|super|suspend|this|throw|true|try|catch|val|var|when|while"
private const val JAVA = "abstract|boolean|break|byte|case|catch|char|class|continue|default|do|double|else|enum|extends|false|final|finally|float|for|if|implements|import|instanceof|int|interface|long|new|null|package|private|protected|public|record|return|short|static|super|switch|synchronized|this|throw|throws|transient|true|try|var|void|volatile|while"

/** 看案例的源码。写着“关键”的那几行，底色是黄的 */
class CodeActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val name = intent.getStringExtra("file") ?: return finish()
        val code = assets.open(name).bufferedReader().readText().replace("\r\n", "\n")
        val view = label(color(code, name), 12f).apply { typeface = Typeface.MONOSPACE; setPadding(14.dp, 12.dp, 14.dp, 24.dp); setTextIsSelectable(true) }
        val root = ScrollView(this).apply { setBackgroundColor(Color.WHITE); addView(HorizontalScrollView(context).apply { addView(view) }) }
        setContentView(root)
        ViewCompat.setOnApplyWindowInsetsListener(root) { it, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            it.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
    }

    private fun color(code: String, name: String): Spannable {
        val text = SpannableString(code)
        val parts = Regex("(/\\*[\\s\\S]*?\\*/|//[^\\n]*)|(\"\"\"[\\s\\S]*?\"\"\"|\"(?:\\\\.|[^\"\\\\\\n])*\")|\\b(${if (name.endsWith(".java")) JAVA else KOTLIN})\\b|(@\\w+)|\\b(\\d[\\w.]*)")
        for (match in parts.findAll(code)) {
            val color = when {
                match.groups[1] != null -> "#15803D"
                match.groups[2] != null -> "#B45309"
                match.groups[3] != null -> "#7C3AED"
                match.groups[4] != null -> "#0891B2"
                else -> "#2563EB"
            }
            text.setSpan(ForegroundColorSpan(Color.parseColor(color)), match.range.first, match.range.last + 1, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        for (match in Regex("[^\\n]*//[^\\n]*关键[^\\n]*").findAll(code))
            text.setSpan(BackgroundColorSpan(Color.parseColor("#FEF3C7")), match.range.first, match.range.last + 1, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
        return text
    }
}
