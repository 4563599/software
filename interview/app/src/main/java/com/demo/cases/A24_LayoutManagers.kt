package com.demo.cases

import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.recyclerview.widget.GridLayoutManager
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import androidx.recyclerview.widget.StaggeredGridLayoutManager
import com.demo.*

/**
 * A24 自定义 LayoutManager
 * 场景：同一个列表、同一个 Adapter，只换 LayoutManager，样子就完全不同。最后一个是自己写的：卡片叠在一起。
 */
class A24_LayoutManagers : CasePage() {
    override val logHeight = 90

    /** 叠起来的卡片：越往左压得越紧。只摆看得见的，滑出去的收回来 */
    class StackManager : RecyclerView.LayoutManager() {
        private var offset = 0
        override fun generateDefaultLayoutParams() = RecyclerView.LayoutParams(110.dp, MATCH)
        override fun canScrollHorizontally() = true                                         // 关键 1：说明自己能横着滑

        override fun onLayoutChildren(recycler: RecyclerView.Recycler, state: RecyclerView.State) = fill(recycler)     // 关键 2：第一次摆放

        override fun scrollHorizontallyBy(dx: Int, recycler: RecyclerView.Recycler, state: RecyclerView.State): Int {  // 关键 3：滑动时重新摆
            val old = offset
            offset = (offset + dx).coerceIn(0, 70.dp * (itemCount - 3))
            fill(recycler)
            return offset - old                                                              // 真正滑了多少，滑到头返回 0
        }

        private fun fill(recycler: RecyclerView.Recycler) {
            detachAndScrapAttachedViews(recycler)                                            // 关键 4：先全部拿下来，放进缓存
            for (i in 0 until itemCount) {
                val x = i * 70.dp - offset
                if (x < -260.dp || x > width) continue                                       // 看不见的不摆
                val view = recycler.getViewForPosition(i)                                    // 关键 5：从缓存里拿，没有才创建
                addView(view)
                measureChildWithMargins(view, 0, 0)
                val left = if (x > 0) x else x / 12                                          // 左边的压紧，看起来叠在一起
                layoutDecorated(view, left + 20.dp, 0, left + 20.dp + getDecoratedMeasuredWidth(view), getDecoratedMeasuredHeight(view))
                view.scaleY = if (x > 0) 1f else (1f + x / 1500f.dp).coerceAtLeast(0.8f)
            }
            recycler.scrapList.toList().forEach { recycler.recycleView(it.itemView) }        // 关键 6：没用上的还回去，不然越滑越多
        }
    }

    private inner class Cards : RecyclerView.Adapter<RecyclerView.ViewHolder>() {
        var made = 0
        override fun getItemCount() = 30
        override fun onCreateViewHolder(parent: ViewGroup, type: Int): RecyclerView.ViewHolder { made++; return object : RecyclerView.ViewHolder(requireContext().box("", C.blue)) {} }
        override fun onBindViewHolder(holder: RecyclerView.ViewHolder, position: Int) {
            (holder.itemView as TextView).apply {
                text = "${position + 1}"; background = round(C.balls[position % C.balls.size], 10, -1); scaleY = 1f
                val manager = list.layoutManager
                layoutParams = when (manager) {
                    is StaggeredGridLayoutManager -> StaggeredGridLayoutManager.LayoutParams(MATCH, (50 + position * 37 % 60).dp)
                    is GridLayoutManager -> GridLayoutManager.LayoutParams(MATCH, 60.dp)
                    is LinearLayoutManager -> RecyclerView.LayoutParams(MATCH, 44.dp)
                    else -> RecyclerView.LayoutParams(110.dp, MATCH)
                }.apply { (this as ViewGroup.MarginLayoutParams).setMargins(3.dp, 3.dp, 3.dp, 3.dp) }
            }
        }
    }

    private lateinit var list: RecyclerView

    override fun build() {
        list = RecyclerView(requireContext())
        add(list, 230)
        fun use(name: String, manager: RecyclerView.LayoutManager) {
            val cards = Cards()
            list.layoutManager = manager; list.adapter = cards
            main.postDelayed({ log("$name：30 个，只创建了 ${cards.made} 个 View") }, 300)
        }
        buttons("一列" to { use("Linear", LinearLayoutManager(context)) }, "四列" to { use("Grid", GridLayoutManager(context, 4)) },
            "瀑布流" to { use("Staggered", StaggeredGridLayoutManager(3, StaggeredGridLayoutManager.VERTICAL)) }, "自己写的：叠卡片" to { use("自己写的", StackManager()) })
        text("叠卡片可以左右滑。这就是“策略模式”：RecyclerView 只管缓存和滑动，怎么摆交给 LayoutManager。")
        use("自己写的", StackManager())
    }
}
