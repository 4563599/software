package com.demo

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.updatePadding
import androidx.fragment.app.Fragment

/** 装案例的页面：上面是标题和“看代码”，下面是案例自己的 Fragment */
class CaseActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val case = Case.find(this, intent.getStringExtra("id")) ?: return finish()
        val bar = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.WHITE)
            setPadding(6.dp, 6.dp, 12.dp, 6.dp)
            addView(label("‹", 28f, C.text).apply { setPadding(12.dp, 0, 14.dp, 4.dp); setOnClickListener { finish() } })
            addView(label("${case.id}  ${case.title}", 16f, C.text, true), LinearLayout.LayoutParams(0, WRAP, 1f))

            addView(label("看代码", 14f, C.blue, true).apply {
                setPadding(10.dp, 8.dp, 4.dp, 8.dp)
                setOnClickListener { startActivity(Intent(context, CodeActivity::class.java).putExtra("file", case.file)) }
            })
        }
        val content = FrameLayout(this).apply { id = R.id.case_content }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(C.page)
            addView(bar, LinearLayout.LayoutParams(MATCH, WRAP))
            addView(View(context).apply { setBackgroundColor(C.line) }, LinearLayout.LayoutParams(MATCH, 1))
            addView(content, LinearLayout.LayoutParams(MATCH, 0, 1f))
        }
        setContentView(root)
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->       // 内容画到了状态栏下面，要自己让开（案例 A29）
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            view.updatePadding(left = bars.left, top = bars.top, right = bars.right, bottom = bars.bottom)
            insets
        }
        if (savedInstanceState == null) {
            val page = when {
                case.hasPage -> Class.forName("com.demo.cases.${case.type}").getDeclaredConstructor().newInstance() as Fragment
                case.onlyComputer != null -> ComputerPage()
                else -> RunPage()
            }
            supportFragmentManager.beginTransaction().replace(R.id.case_content, page).commit()
        }
    }

}
