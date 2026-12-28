package com.demo.cases

import android.content.Context
import android.view.Gravity
import android.view.MotionEvent
import android.widget.FrameLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.TextView
import com.demo.*

/**
 * A19 事件分发
 * 场景：像公司派活。经理（外层）→ 组长（内层）→ 员工（View）。谁拦下来，谁接手，看日志一清二楚。
 */
class A19_TouchEvents : CasePage() {
    override val logHeight = 330
    // 0 都不处理，1 View 处理，2 内层拦截，3 按住移动时拦截
    private var who = 0

    private fun name(event: MotionEvent) = when (event.actionMasked) { MotionEvent.ACTION_DOWN -> "按下"; MotionEvent.ACTION_MOVE -> "移动"; MotionEvent.ACTION_UP -> "抬起"; MotionEvent.ACTION_CANCEL -> "取消"; else -> "其他" }
    // 移动事件太多，只记前两次
    private var lastMove = 0
    private fun note(level: Int, text: String, event: MotionEvent) { if (event.actionMasked != MotionEvent.ACTION_MOVE || lastMove < 2) log("  ".repeat(level) + "$text（${name(event)}）") }

    inner class Group(context: Context, private val title: String, private val level: Int) : FrameLayout(context) {
        // ① 先问：要不要派下去
        override fun dispatchTouchEvent(event: MotionEvent): Boolean { if (level == 0 && event.actionMasked == MotionEvent.ACTION_DOWN) lastMove = 0; note(level, "$title.dispatch", event); return super.dispatchTouchEvent(event).also { if (level == 0 && event.actionMasked == MotionEvent.ACTION_MOVE) lastMove++ } }
        // 只有 ViewGroup 有
        override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
            // ② 再问：拦不拦？返回 true 就不往下派了，自己处理（关键）
            val stop = level == 1 && (who == 2 || who == 3 && event.actionMasked == MotionEvent.ACTION_MOVE)
            note(level, "$title.onIntercept → $stop", event)
            return stop
        }
        override fun onTouchEvent(event: MotionEvent): Boolean { val mine = level == 1 && who >= 2; note(level, "$title.onTouchEvent → $mine", event); return mine }
    }

    inner class Leaf(context: Context) : TextView(context) {
        // ③ 派到最里面的 View
        override fun dispatchTouchEvent(event: MotionEvent): Boolean { note(2, "View.dispatch", event); return super.dispatchTouchEvent(event) }
        override fun onTouchEvent(event: MotionEvent): Boolean {
            // ④ 要不要处理？按下时返回 false，后面的移动、抬起都不会再来（关键）
            val mine = who == 1 || who == 3
            note(2, "View.onTouchEvent → $mine", event)
            return mine
        }
    }

    override fun build() {
        val context = requireContext()
        add(RadioGroup(context).apply {
            // ⑤ 换一种情况，再按下面的方块
            listOf("都不处理", "View 处理", "内层一开始就拦下", "按下给 View，移动时内层抢走").forEachIndexed { i, text -> addView(RadioButton(context).apply { id = 100 + i; this.text = text; textSize = 13f; minHeight = 0; setPadding(8.dp, 3.dp, 0, 3.dp) }) }
            check(100)
            setOnCheckedChangeListener { _, id -> who = id - 100; clearLog() }
        })
        val outer = Group(context, "外层", 0).apply { background = round(0xFFDBEAFE.toInt()) }
        val inner = Group(context, "内层", 1).apply { background = round(0xFF93C5FD.toInt()) }
        val leaf = Leaf(context).apply { text = "按这里，再拖一下"; gravity = Gravity.CENTER; setTextColor(-1); background = round(C.blue) }
        inner.addView(leaf, FrameLayout.LayoutParams(MATCH, MATCH).apply { setMargins(24.dp, 18.dp, 24.dp, 18.dp) })
        outer.addView(inner, FrameLayout.LayoutParams(MATCH, MATCH).apply { setMargins(24.dp, 14.dp, 24.dp, 14.dp) })
        add(outer, 130)
        text("看第一次“按下”：从外往里派，没人要就从里往外退回来。谁在按下时说了 true，后面的就都给谁。被中途抢走的，会收到一个“取消”。")
    }
}
