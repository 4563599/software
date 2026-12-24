package com.demo

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.doOnPreDraw
import androidx.core.view.updatePadding
import androidx.core.widget.doAfterTextChanged
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.demo.cases.Startup

/** 案例清单。run.bat A16 会带着编号打开它，再直接跳到那个案例 */
class MainActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        Startup.mark("MainActivity.onCreate")
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val list = RecyclerView(this).apply { layoutManager = LinearLayoutManager(context); clipToPadding = false; setPadding(16.dp, 4.dp, 16.dp, 24.dp) }
        val search = EditText(this).apply {
            hint = "搜案例，例如 Handler"; textSize = 15f; setSingleLine()
            background = round(Color.WHITE, 10, C.line); setPadding(14.dp, 10.dp, 14.dp, 10.dp)
        }
        val kinds = LinearLayout(this).apply { setPadding(16.dp, 4.dp, 8.dp, 4.dp) }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(C.page)
            addView(label("开发案例", 22f, C.text, true).apply { setPadding(16.dp, 14.dp, 16.dp, 8.dp) })
            addView(search, LinearLayout.LayoutParams(MATCH, WRAP).apply { setMargins(16.dp, 0, 16.dp, 6.dp) })
            addView(HorizontalScrollView(context).apply { isHorizontalScrollBarEnabled = false; addView(kinds) })
            addView(list, LinearLayout.LayoutParams(MATCH, 0, 1f))
        }
        setContentView(root)
        ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
            view.updatePadding(top = bars.top, bottom = bars.bottom)
            insets
        }
        var kind = ""
        fun show() {
            val word = search.text.trim()
            val found = Case.all(this).filter { case -> (kind.isEmpty() || case.id[0] in kind) && (case.id + case.title + case.see).contains(word, true) }
            list.adapter = Rows(found.groupBy { it.group }.flatMap { (group, cases) -> listOf<Any>(group) + cases }) { open(it.id) }
            for (i in 0 until kinds.childCount) (kinds.getChildAt(i) as TextView).let {
                it.setTextColor(if (it.tag == kind) Color.WHITE else C.soft)
                it.background = round(if (it.tag == kind) C.blue else Color.WHITE, 16)
            }
        }
        for ((name, letters) in listOf("全部" to "", "Java" to "JTVU", "Kotlin" to "K", "安卓" to "A", "算法" to "S", "设计模式" to "D", "网络" to "N"))
            kinds.addView(label(name, 13f).apply { tag = letters; setPadding(13.dp, 6.dp, 13.dp, 6.dp); setOnClickListener { kind = letters; show() } }, LinearLayout.LayoutParams(WRAP, WRAP).apply { rightMargin = 8.dp })
        search.doAfterTextChanged { show() }
        show()
        if (savedInstanceState == null) intent.getStringExtra("id")?.let(::open)
        root.doOnPreDraw { it.post { Startup.firstFrame(this) } }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        intent.getStringExtra("id")?.let(::open)
    }

    private fun open(id: String) {
        if (Case.find(this, id) != null) startActivity(Intent(this, CaseActivity::class.java).putExtra("id", id))
    }

    private class Rows(val rows: List<Any>, val open: (Case) -> Unit) : RecyclerView.Adapter<Rows.Holder>() {
        class Holder(view: View) : RecyclerView.ViewHolder(view)
        override fun getItemCount() = rows.size
        override fun getItemViewType(position: Int) = if (rows[position] is Case) 1 else 0

        override fun onCreateViewHolder(parent: ViewGroup, type: Int): Holder {
            val view = if (type == 0) parent.context.label("", 14f, C.soft, true).apply { setPadding(4.dp, 18.dp, 0, 6.dp) }
            else LinearLayout(parent.context).apply {
                orientation = LinearLayout.VERTICAL
                background = round(Color.WHITE, 10)
                setPadding(14.dp, 11.dp, 14.dp, 11.dp)
                addView(context.label("", 15f, C.text, true))
                addView(context.label("", 12.5f, C.soft).apply { setPadding(0, 3.dp, 0, 0) })
            }
            view.layoutParams = RecyclerView.LayoutParams(MATCH, WRAP).apply { bottomMargin = 8.dp }
            return Holder(view)
        }

        override fun onBindViewHolder(holder: Holder, position: Int) {
            when (val row = rows[position]) {
                is Case -> (holder.itemView as LinearLayout).let {
                    (it.getChildAt(0) as TextView).text = "${row.id}  ${row.title}"
                    (it.getChildAt(1) as TextView).text = (if (row.onlyComputer != null) "【在电脑上运行】" else "") + row.see
                    it.setOnClickListener { open(row) }
                }
                else -> (holder.itemView as TextView).text = row.toString()
            }
        }
    }
}
