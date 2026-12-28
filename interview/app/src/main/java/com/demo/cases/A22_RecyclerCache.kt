package com.demo.cases

import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ListView
import android.widget.TextView
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.demo.*

/**
 * A22 RecyclerView 与 ListView 的缓存
 * 场景：1000 个充电桩的列表。滑动时到底创建了多少个 View？
 */
class A22_RecyclerCache : CasePage() {
    private var created = 0; private var bound = 0
    private var listCreated = 0; private var listFound = 0
    private var reuse = true

    inner class Rows : RecyclerView.Adapter<Rows.Holder>() {
        inner class Holder(val text: TextView) : RecyclerView.ViewHolder(text)
        override fun getItemCount() = 1000
        // 贵：创建 View
        // ① 贵：创建 View
        override fun onCreateViewHolder(parent: ViewGroup, type: Int) = Holder(row()).also { created++ }
        // 便宜：只换内容
        // ② 便宜：只换内容
        override fun onBindViewHolder(holder: Holder, position: Int) { bound++; holder.text.text = "桩 $position"; holder.text.setBackgroundColor(if (position % 2 == 0) 0xFFEFF6FF.toInt() else -1) }
    }

    inner class OldRows : BaseAdapter() {
        override fun getCount() = 1000
        override fun getItem(position: Int) = position
        override fun getItemId(position: Int) = position.toLong()
        override fun getView(position: Int, old: View?, parent: ViewGroup): View {
            // 关键：old 就是滑出去的那个，不用就每次都新建
            // ③ ListView 要自己决定用不用旧的
            val view = (if (reuse) old else null) ?: row().also { listCreated++ }
            listFound++
            return (view as TextView).apply { text = "桩 $position" }
        }
    }

    private fun row() = requireContext().label("", 15f).apply { setPadding(12.dp, 14.dp, 12.dp, 14.dp); layoutParams = RecyclerView.LayoutParams(MATCH, WRAP) }

    override fun build() {
        val context = requireContext()
        val rows = RecyclerView(context).apply { layoutManager = LinearLayoutManager(context); adapter = Rows() }
        val list = ListView(context).apply { adapter = OldRows() }
        compare("ListView", list, "RecyclerView", rows, 190, judge = false)
        val bars = bars()

        fun show() {
            bars.put("RecyclerView 创建", created.toDouble(), "$created 个", C.green); bars.put("RecyclerView 换内容", bound.toDouble(), "$bound 次", C.blue)
            bars.put("ListView 创建", listCreated.toDouble(), "$listCreated 个", if (reuse) C.green else C.red); bars.put("ListView getView", listFound.toDouble(), "$listFound 次", C.blue)
        }
        fun scroll(name: String) {
            created = 0; bound = 0; listCreated = 0; listFound = 0
            var step = 0
            val move = object : Runnable { override fun run() { rows.scrollBy(0, 40.dp); list.scrollListBy(40.dp); if (++step < 100) main.postDelayed(this, 8) else { show(); log("$name：滑过 $listFound 行，RecyclerView 新建 $created 个，ListView 新建 $listCreated 个") } } }
            move.run()
        }
        // ④ 两个按钮：都复用、ListView 故意不复用
        buttons("往下滑（都复用）" to { reuse = true; scroll("都复用") }, "ListView 不用 convertView" to { reuse = false; scroll("ListView 不复用") },
            "往回滑一点点" to {
                val before = bound
                // ⑤ 往回滑一行：刚滑出去的，内容不用换
                rows.scrollBy(0, -48.dp); main.postDelayed({ log("往回一行，重新换内容 ${bound - before} 次：刚滑出去的 2 个原样留着（mCachedViews），直接拿来用"); show() }, 100)
            })
        text("RecyclerView 找 View 的顺序：\n1. 还在屏幕上的（mAttachedScrap）\n2. 刚滑出去的，默认留 2 个，内容都不用换（mCachedViews）\n3. 你自己加的缓存（ViewCacheExtension，基本不用）\n4. 缓存池，每种类型留 5 个，要重新换内容（RecycledViewPool）\n都没有，才创建新的。")
    }
}
