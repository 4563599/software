package com.demo

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.RemoteException
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.widget.NestedScrollView
import androidx.fragment.app.Fragment

/** Java、Kotlin 案例的页面：打开就运行，打印什么就显示什么，和在电脑上运行一样。结果下面是讲解和完整代码，可以对着看 */
class RunPage : Fragment() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var case: Case
    private var output: TextView? = null
    private var state: TextView? = null
    private var link: ServiceConnection? = null
    private var turn = 0
    private var started = 0L
    private val clock = object : Runnable {            // 有的案例要跑好几秒，让人看到它在动
        override fun run() { state?.text = "正在运行… ${(now() - started) / 1000} 秒"; main.postDelayed(this, 1000) }
    }

    override fun onCreateView(inflater: LayoutInflater, container: ViewGroup?, saved: Bundle?): View {
        val context = requireContext()
        case = Case.find(context, requireActivity().intent.getStringExtra("id"))!!
        output = context.label("", 11.5f, Color.parseColor("#E5E7EB")).apply {
            typeface = Typeface.MONOSPACE
            setPadding(12.dp, 10.dp, 12.dp, 20.dp)
            setTextIsSelectable(true)
        }
        state = context.label("", 13f, C.soft)
        output!!.background = round(Color.parseColor("#111827"))
        val column = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(16.dp, 12.dp, 16.dp, 24.dp)
            fun add(view: View) = addView(view, LinearLayout.LayoutParams(MATCH, WRAP).apply { if (childCount > 0) topMargin = 10.dp })
            add(context.label("看什么：" + case.see, 13f, C.soft).apply { background = round(Color.WHITE); setPadding(12.dp, 10.dp, 12.dp, 10.dp) })
            add(LinearLayout(context).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(context.button("重新运行") { start() })
                addView(state, LinearLayout.LayoutParams(0, WRAP, 1f).apply { leftMargin = 12.dp })
            })
            add(context.studyLinks())
            add(output!!)
            addStudy(case)
        }
        val page = NestedScrollView(context).apply { addView(column) }
        // 正在看下面的讲解和代码时，上面的结果还会变长，跟着往下挪，看到哪里还停在哪里
        output!!.addOnLayoutChangeListener { _, _, top, _, bottom, _, oldTop, _, oldBottom ->
            if (oldBottom > 0 && page.scrollY > oldBottom) page.scrollBy(0, (bottom - top) - (oldBottom - oldTop))
        }
        start()
        return page
    }

    override fun onDestroyView() {
        stop()
        output = null
        state = null
        super.onDestroyView()
    }

    private fun start() {
        stop()
        turn++
        output?.text = ""
        state?.text = "正在运行…"
        val old = process
        if (old != null && old.isBinderAlive) try {
            old.linkToDeath({ main.post(::connect) }, 0)            // 等上一次的进程结束了，再开新的
            return
        } catch (_: RemoteException) { }
        connect()
    }

    private fun connect() {
        val context = context ?: return
        if (output == null || link != null) return
        val receiver = Messenger(Handler(Looper.getMainLooper()) { message -> if (message.arg1 == turn) receive(message); true })
        link = object : ServiceConnection {
            override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                process = binder
                started = now()
                main.postDelayed(clock, 1000)
                Messenger(binder).send(Message.obtain(null, 0, turn, 0).apply { replyTo = receiver; data = Bundle().apply { putString("main", case.main) } })
            }
            override fun onServiceDisconnected(name: ComponentName) { stop(); state?.text = "运行它的进程中途没了，再运行一次试试" }
        }
        context.applicationContext.bindService(Intent(context, RunService::class.java), link!!, Context.BIND_AUTO_CREATE)
    }

    private fun stop() {
        main.removeCallbacks(clock)
        link?.let { requireContext().applicationContext.unbindService(it) }
        link = null
    }

    private fun receive(message: Message) {
        if (message.what == RunService.DONE) { main.removeCallbacks(clock); state?.text = "运行完了，用了 %.1f 秒".format((now() - started) / 1000.0); return }
        val view = output ?: return
        val text = SpannableStringBuilder(view.text).append(message.data.getString("text"))
        for (old in text.getSpans(0, text.length, ForegroundColorSpan::class.java)) text.removeSpan(old)
        var from = 0
        for (line in text.toString().split("\n")) {
            val color = when { line.startsWith("==") -> "#93C5FD"; line.trimStart().startsWith("√") -> "#4ADE80"; line.trimStart().startsWith("×") -> "#F87171"; else -> null }
            if (color != null) text.setSpan(ForegroundColorSpan(Color.parseColor(color)), from, from + line.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            from += line.length + 1
        }
        view.text = text
    }

    companion object { private var process: IBinder? = null }
}
