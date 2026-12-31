package com.demo.cases

import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import androidx.viewpager.widget.PagerAdapter
import androidx.viewpager.widget.ViewPager
import com.demo.*

/**
 * A20 ViewPager 套 ViewPager
 * 场景：大页面能左右滑，第一页上面有一个轮播图，也能左右滑。手指在轮播图上滑，到底滑哪个？
 */
class A20_NestedPager : CasePage() {
    override val logHeight = 120

    /** 坏：外层什么都抢。真正的 ViewPager 自己处理了这种情况，这里故意关掉，好看出冲突 */
    class GreedyPager(context: Context) : ViewPager(context) {
        var greedy = true
        // ① 有冲突：总是回答“里面不能滑”，外层就全抢走
        override fun canScroll(view: View, checkV: Boolean, dx: Int, x: Int, y: Int) = if (greedy) false else super.canScroll(view, checkV, dx, x, y)
    }

    /** 好：轮播图自己说“先别抢”，滑到头了再让给外层 */
    class PolitePager(context: Context) : ViewPager(context) {
        var polite = false
        private var downX = 0f
        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            if (polite) when (event.actionMasked) {
                // ② 解决：按下时告诉上层，先别拦（关键）
                MotionEvent.ACTION_DOWN -> { downX = event.x; parent.requestDisallowInterceptTouchEvent(true) }
                MotionEvent.ACTION_MOVE -> {
                    val toLeft = event.x < downX
                    val end = if (toLeft) currentItem == adapter!!.count - 1 else currentItem == 0
                    // ③ 滑到头了，还给上层（关键）
                    parent.requestDisallowInterceptTouchEvent(!end)
                }
            }
            return super.dispatchTouchEvent(event)
        }
    }

    private class Pages(val views: List<View>) : PagerAdapter() {
        override fun getCount() = views.size
        override fun isViewFromObject(view: View, item: Any) = view === item
        override fun instantiateItem(box: ViewGroup, position: Int): Any = views[position].also { box.addView(it) }
        override fun destroyItem(box: ViewGroup, position: Int, item: Any) = box.removeView(item as View)
    }

    override fun build() {
        val context = requireContext()
        val inner = PolitePager(context).apply { adapter = Pages(List(3) { context.box("轮播图 ${it + 1} / 3", C.balls[it + 1]) }) }
        val first = android.widget.FrameLayout(context).apply {
            background = round(0xFFDBEAFE.toInt())
            addView(inner, android.widget.FrameLayout.LayoutParams(MATCH, 110.dp).apply { setMargins(16.dp, 16.dp, 16.dp, 0) })
            addView(context.label("大页面 1：在轮播图上左右滑", 13f), android.widget.FrameLayout.LayoutParams(WRAP, WRAP, 81).apply { bottomMargin = 14.dp })
        }
        val outer = GreedyPager(context).apply { adapter = Pages(listOf<View>(first) + List(2) { context.box("大页面 ${it + 2}", C.balls[it + 4]) }) }
        outer.addOnPageChangeListener(object : ViewPager.SimpleOnPageChangeListener() { override fun onPageSelected(position: Int) = log("大页面 → ${position + 1}") })
        inner.addOnPageChangeListener(object : ViewPager.SimpleOnPageChangeListener() { override fun onPageSelected(position: Int) = log("    轮播图 → ${position + 1}") })

        val state = add(TextView(context).apply { textSize = 14f; setTextColor(C.red) })
        fun mode(on: Boolean) { inner.polite = on; state.text = if (on) "现在：轮播图先滑，滑到最后一张才轮到大页面" else "现在：外层全抢走，轮播图滑不动"; state.setTextColor(if (on) C.green else C.red); outer.setCurrentItem(0, false); inner.setCurrentItem(0, false) }
        add(outer, 190)
        // ④ 两个按钮：切换有冲突、解决了，再去轮播图上滑
        buttons("有冲突" to { mode(false) }, "解决了" to { mode(true) })
        text("另一种办法是外层自己判断：重写 onInterceptTouchEvent，手指在轮播图上就不拦。新项目用 ViewPager2 + NestedScrollableHost，道理一样。")
        mode(false)
    }
}
