package com.demo.cases

import android.view.ViewGroup
import android.widget.TextView
import androidx.recyclerview.widget.DiffUtil
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.demo.*

/**
 * A23 列表怎么刷新
 * 场景：8 个充电桩，只有 3 号的电量变了。
 */
class A23_ListUpdate : CasePage() {
    data class Row(val id: Int, val power: Int)

    inner class Rows : RecyclerView.Adapter<Rows.Holder>() {
        var data = List(8) { Row(it + 1, 50) }
        var binds = ArrayList<String>()
        // 每个桩刷新过几次
        private val times = HashMap<Int, Int>()
        private fun count(row: Row) = (times[row.id] ?: 0).plus(1).also { times[row.id] = it }
        inner class Holder(val text: TextView) : RecyclerView.ViewHolder(text)
        override fun getItemCount() = data.size
        override fun onCreateViewHolder(parent: ViewGroup, type: Int) = Holder(requireContext().label("", 14f).apply { setPadding(12.dp, 5.dp, 12.dp, 5.dp); layoutParams = RecyclerView.LayoutParams(MATCH, WRAP) })
        override fun onBindViewHolder(holder: Holder, position: Int) {
            val row = data[position]
            holder.text.text = "${row.id} 号桩：${row.power}%      这行刷新过 ${count(row)} 次"
            // 刷新的行闪一下黄色
            holder.text.setBackgroundColor(0xFFFDE68A.toInt()); main.postDelayed({ holder.text.setBackgroundColor(-1) }, 700)
            binds += "${row.id} 号"
        }
        override fun onBindViewHolder(holder: Holder, position: Int, parts: List<Any>) {
            if (parts.isEmpty()) return super.onBindViewHolder(holder, position, parts)
            // 关键：有 payload 就只改一小块，图片不会闪
            holder.text.text = "${data[position].id} 号桩：${data[position].power}%      这次只改了数字"
            binds += "${data[position].id} 号的数字"
        }
    }

    override fun build() {
        val rows = Rows()
        add(RecyclerView(requireContext()).apply { layoutManager = LinearLayoutManager(context); adapter = rows; background = round(-1) }, 250)

        fun change(name: String, new: List<Row>, how: (List<Row>) -> Unit) {
            rows.binds = ArrayList()
            val old = rows.data
            rows.data = new
            how(old)
            main.postDelayed({ (if (rows.binds.size > 3) ::bad else ::good)("$name：刷新了 ${rows.binds.size} 行 ${rows.binds}") }, 500)
        }
        fun charge() = rows.data.map { if (it.id == 3) it.copy(power = (it.power + 5) % 100) else it }

        // ① 全部刷新：8 行都闪
        buttons("notifyDataSetChanged" to { change("全部刷新", charge()) { rows.notifyDataSetChanged() } },
            // ② 只刷新 3 号那一行
            "notifyItemChanged" to { change("只刷新一行", charge()) { rows.notifyItemChanged(rows.data.indexOfFirst { it.id == 3 }) } },
            // ③ 只刷新 3 号的数字，走上面带 parts 的方法
            "带 payload" to { change("只刷新一行里的数字", charge()) { rows.notifyItemChanged(rows.data.indexOfFirst { it.id == 3 }, "power") } },
            "打乱顺序，用 DiffUtil" to {
                // ④ 顺序全乱了，让 DiffUtil 自己找不同
                change("DiffUtil 自己找不同", charge().shuffled()) { old ->
                    val new = rows.data
                    DiffUtil.calculateDiff(object : DiffUtil.Callback() {
                        override fun getOldListSize() = old.size
                        override fun getNewListSize() = new.size
                        // 关键：是不是同一个桩
                        override fun areItemsTheSame(a: Int, b: Int) = old[a].id == new[b].id
                        // 关键：内容变了没有
                        override fun areContentsTheSame(a: Int, b: Int) = old[a] == new[b]
                    }).dispatchUpdatesTo(rows)
                }
            })
        text("DiffUtil 会自动移动、只刷新变了的，还有动画。平时直接用 ListAdapter，把新列表 submitList 进去就行，它在子线程里比较。")
    }
}
