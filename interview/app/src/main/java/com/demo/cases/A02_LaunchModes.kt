package com.demo.cases

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import com.demo.*

/**
 * A02 四种启动模式、onNewIntent
 * 场景：点通知打开聊天页，已经开着一个聊天页时，应该再开一个，还是用原来的？
 * 模式写在 AndroidManifest.xml 里，这几个 Activity 的代码完全一样。
 */
class A02_LaunchModes : CasePage() {
    override fun build() {
        text("standard：每次都新开一个\nsingleTop：自己在最上面时，用原来的\nsingleTask：栈里有就用原来的，并把上面的全关掉\nsingleInstance：自己单独占一个任务栈")
        // ① 四个按钮，代码完全一样，差别只写在清单里
        buttons("打开 standard" to { start(StandardActivity::class.java) }, "打开 singleTop" to { start(SingleTopActivity::class.java) },
            "打开 singleTask" to { start(SingleTaskActivity::class.java) }, "打开 singleInstance" to { start(SingleInstanceActivity::class.java) })
        text("建议这样试：\n1. 连点两次 standard，看到 #号 变了，栈里有两个\n2. 连点两次 singleTop，#号 没变，走了 onNewIntent\n3. 先开 singleTask，再开两个 standard，再开 singleTask，上面的全没了")
        // 等被关掉的页面真的销毁
        val watch = Events.listen("life") { if (it.contains("onResume")) main.postDelayed({ log("现在的栈：\n" + Stack.text()) }, 700) }
        onClose(watch)
    }

    private fun start(type: Class<*>) = startActivity(Intent(context, type))
}

open class ModeActivity : AppCompatActivity() {
    private var reused = 0
    private lateinit var info: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        info = label("", 15f)
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(20.dp, 60.dp, 20.dp, 20.dp); setBackgroundColor(Color.WHITE) }
        column.addView(info)
        for (type in listOf(StandardActivity::class.java, SingleTopActivity::class.java, SingleTaskActivity::class.java, SingleInstanceActivity::class.java))
            // ② 在新页面里也能接着点
            column.addView(button("打开 ${name(type)}") { startActivity(Intent(this, type)) }, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = 10.dp })
        setContentView(ScrollView(this).apply { addView(column) })
    }

    // 关键：用原来的那个时，不会走 onCreate，走这里
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // 关键：不写这句，getIntent() 拿到的还是旧的
        setIntent(intent)
        reused++
    }

    override fun onResume() {
        super.onResume()
        show()
        // 被关掉的页面晚一点才真正销毁，再看一次
        info.postDelayed(::show, 700)
    }

    private fun show() { info.text = "${name(javaClass)}  第 #${Stack.number(this)} 个\n任务栈 $taskId\nonNewIntent 走了 $reused 次\n\n${Stack.text()}" }

    private fun name(type: Class<*>) = type.simpleName.removeSuffix("Activity").replaceFirstChar { it.lowercase() }
}

class StandardActivity : ModeActivity()
class SingleTopActivity : ModeActivity()
class SingleTaskActivity : ModeActivity()
class SingleInstanceActivity : ModeActivity()
