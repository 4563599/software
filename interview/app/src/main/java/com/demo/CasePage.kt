package com.demo

import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.SpannableString
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.widget.SwitchCompat
import androidx.core.widget.NestedScrollView
import androidx.fragment.app.Fragment

/**
 * 所有 Android 案例的父类。上面是操作区，往下拉是讲解和完整代码；最下面是日志区。
 * 子类只要写 build()，用 text、buttons、compare、log 这几个方法拼出页面，这样案例文件里剩下的都是关键代码。
 */
abstract class CasePage : Fragment() {
    protected val main = Handler(Looper.getMainLooper())
    private lateinit var column: LinearLayout
    private var logText: TextView? = null
    private var logScroll: ScrollView? = null
    private var opened = now()
    private val closers = ArrayList<() -> Unit>()
    protected open val logHeight = 210      // 日志区多高；0 就是不要日志区

    abstract fun build()

    override fun onCreateView(inflater: LayoutInflater, container: ViewGroup?, state: Bundle?): View {
        opened = now()
        val context = requireContext()
        val case = Case.all(context).first { it.type == javaClass.simpleName }
        column = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; setPadding(16.dp, 12.dp, 16.dp, 16.dp) }
        val root = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL }
        val page = NestedScrollView(context).apply { addView(column); isFillViewport = true }
        root.addView(page, LinearLayout.LayoutParams(MATCH, 0, 1f))
        if (logHeight > 0) {
            logText = context.label("", 12f, Color.parseColor("#E5E7EB")).apply { typeface = Typeface.MONOSPACE; setPadding(12.dp, 8.dp, 12.dp, 12.dp) }
            logScroll = ScrollView(context).apply { setBackgroundColor(Color.parseColor("#111827")); addView(logText) }
            root.addView(logScroll, LinearLayout.LayoutParams(MATCH, minOf(logHeight.dp, resources.displayMetrics.heightPixels * 2 / 5)))
        }
        add(context.label("看什么：" + case.see, 13f, C.soft).apply { background = round(Color.WHITE); setPadding(12.dp, 10.dp, 12.dp, 10.dp) })
        add(context.studyLinks())
        build()
        column.addStudy(case)
        // 往下看讲解和代码时，把日志区收起来，地方更大；回到上面再显示
        val explain = column.findViewWithTag<View>(EXPLAIN)
        page.setOnScrollChangeListener(NestedScrollView.OnScrollChangeListener { _, _, y, _, _ ->
            logScroll?.visibility = if (explain != null && y > explain.top - 20.dp) View.GONE else View.VISIBLE
        })
        return root
    }

    override fun onDestroyView() {
        main.removeCallbacksAndMessages(null)       // 页面没了，还没执行的都取消（案例 A36 讲为什么）
        closers.forEach { it() }
        closers.clear()
        logText = null
        logScroll = null
        super.onDestroyView()
    }

    /** 页面关闭时要做的收尾 */
    protected fun onClose(action: () -> Unit) { closers += action }

    protected fun <T : View> add(view: T, height: Int = WRAP, top: Int = 10): T {
        column.addView(view, LinearLayout.LayoutParams(MATCH, if (height > 0) height.dp else height).apply { topMargin = top.dp })
        return view
    }

    protected fun title(text: String) = add(requireContext().label(text, 16f, C.text, true), top = 18)
    protected fun text(text: CharSequence) = add(requireContext().label(text, 13f, C.soft), top = 6)

    protected fun buttons(vararg items: Pair<String, () -> Unit>) {
        val flow = FlowLayout(requireContext())
        for ((name, action) in items) flow.addView(requireContext().button(name) { action() })
        add(flow)
    }

    protected fun switch(name: String, on: Boolean = false, action: (Boolean) -> Unit) = add(SwitchCompat(requireContext()).apply {
        text = name; isChecked = on; textSize = 14f
        setOnCheckedChangeListener { _, value -> action(value) }
    })

    /** 左右对比：左边红字是不好的写法，右边绿字是好的写法 */
    protected fun compare(left: String, leftView: View, right: String, rightView: View, height: Int = 140, judge: Boolean = true) {
        val row = LinearLayout(requireContext())
        listOf(Triple(left, leftView, if (judge) C.red else C.blue), Triple(right, rightView, if (judge) C.green else C.blue)).forEachIndexed { i, (name, view, color) ->
            row.addView(LinearLayout(context).apply {
                orientation = LinearLayout.VERTICAL
                background = round(Color.WHITE, line = C.line)
                setPadding(8.dp, 6.dp, 8.dp, 8.dp)
                addView(context.label(name, 13f, color, true).apply { gravity = Gravity.CENTER })
                addView(view, LinearLayout.LayoutParams(MATCH, if (height > 0) height.dp else WRAP).apply { topMargin = 6.dp })
            }, LinearLayout.LayoutParams(0, MATCH, 1f).apply { if (i == 1) leftMargin = 10.dp })
        }
        add(row)
    }

    protected fun bars() = add(Bars(requireContext()), top = 14)

    /** 放到子线程做，出错就写进日志 */
    protected fun work(action: () -> Unit) = Thread {
        try { action() } catch (e: Exception) { bad("${e.javaClass.simpleName}：${e.message}") }
    }.start()

    /** 回到主线程。页面已经关了就不做 */
    protected fun ui(action: () -> Unit) { Handler(Looper.getMainLooper()).post { if (view != null) action() } }

    protected fun log(text: String) = write(text, 0)
    protected fun good(text: String) = write("√ $text", Color.parseColor("#4ADE80"))
    protected fun bad(text: String) = write("× $text", Color.parseColor("#F87171"))
    protected fun clearLog() { logText?.text = "" }

    /** 哪个线程都能调，会自动转到主线程去显示 */
    private fun write(text: String, color: Int) {
        val at = now() - opened
        val show = Runnable {
            val view = logText ?: return@Runnable
            val line = SpannableString("%6d  %s\n".format(at, text))
            line.setSpan(ForegroundColorSpan(Color.parseColor("#6B7280")), 0, 6, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            if (color != 0) line.setSpan(ForegroundColorSpan(color), 8, line.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            val all = SpannableStringBuilder(view.text)
            if (all.length > 12_000) all.delete(0, 4_000)
            view.text = all.append(line)
            logScroll?.let { it.post { it.fullScroll(View.FOCUS_DOWN) } }
        }
        if (Looper.myLooper() == Looper.getMainLooper()) show.run() else Handler(Looper.getMainLooper()).post(show)
    }
}
