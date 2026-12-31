package com.demo.cases

import android.content.Context
import android.graphics.Color
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import androidx.customview.widget.ViewDragHelper
import com.demo.*
import kotlin.math.abs

/**
 * A34 ViewDragHelper
 * 场景：列表左滑出现“删除”；还有一个能随便拖、松手自动贴边的球。
 */
class A34_DragHelper : CasePage() {
    /** 左滑出现删除 */
    inner class SwipeRow(context: Context) : FrameLayout(context) {
        // ① 上面这一层盖住“删除”，能被拖开
        private val front = context.label("往左滑我，出现删除", 15f).apply { setBackgroundColor(Color.WHITE); setPadding(14.dp, 14.dp, 0, 14.dp) }
        private val open get() = 80.dp
        private val helper: ViewDragHelper = ViewDragHelper.create(this, object : ViewDragHelper.Callback() {
            // 关键 1：哪个能拖
            override fun tryCaptureView(child: View, pointer: Int) = child === front
            // 关键 2：最多拖到哪
            override fun clampViewPositionHorizontal(child: View, left: Int, dx: Int) = left.coerceIn(-open, 0)
            override fun getViewHorizontalDragRange(child: View) = open
            // 关键 3：松手去哪
            override fun onViewReleased(child: View, vx: Float, vy: Float) {
                val to = if (child.left < -open / 2 || vx < -800) -open else 0
                helper.settleCapturedViewAt(to, 0)
                postInvalidateOnAnimation()
                log(if (to == 0) "松手：没到一半，弹回去" else "松手：过了一半，停在打开的位置")
            }
        })
        init {
            addView(context.label("删除", 14f, Color.WHITE, true).apply { gravity = 17; setBackgroundColor(C.red); setOnClickListener { good("点了删除") } }, LayoutParams(80.dp, MATCH, 5))
            addView(front, LayoutParams(MATCH, MATCH))
        }
        override fun onInterceptTouchEvent(event: MotionEvent) = helper.shouldInterceptTouchEvent(event)
        // 关键 4：把触摸交给它
        override fun onTouchEvent(event: MotionEvent): Boolean { helper.processTouchEvent(event); if (abs(front.left) > 5) parent.requestDisallowInterceptTouchEvent(true); return true }
        // 关键 5：松手后的动画
        override fun computeScroll() { if (helper.continueSettling(true)) postInvalidateOnAnimation() }
    }

    /** 拖动的球，松手贴边 */
    inner class DragArea(context: Context) : FrameLayout(context) {
        private val ball = context.box("拖", C.blue).apply { background = round(C.blue, 28) }
        private val helper: ViewDragHelper = ViewDragHelper.create(this, object : ViewDragHelper.Callback() {
            // ② 小球也是这几个回答：谁能拖、拖到哪、松手去哪
            override fun tryCaptureView(child: View, pointer: Int) = child === ball
            override fun clampViewPositionHorizontal(child: View, left: Int, dx: Int) = left.coerceIn(0, width - child.width)
            override fun clampViewPositionVertical(child: View, top: Int, dy: Int) = top.coerceIn(0, height - child.height)
            override fun onViewReleased(child: View, vx: Float, vy: Float) { val right = child.left + child.width / 2 > width / 2; helper.settleCapturedViewAt(if (right) width - child.width else 0, child.top); postInvalidateOnAnimation(); log("松手：离${if (right) "右" else "左"}边近，贴过去") }
        })
        init { background = round(Color.WHITE); addView(ball, LayoutParams(56.dp, 56.dp)) }
        override fun onInterceptTouchEvent(event: MotionEvent) = helper.shouldInterceptTouchEvent(event)
        override fun onTouchEvent(event: MotionEvent): Boolean { if (event.actionMasked == 0) parent.requestDisallowInterceptTouchEvent(true); helper.processTouchEvent(event); return true }
        override fun computeScroll() { if (helper.continueSettling(true)) postInvalidateOnAnimation() }
    }

    override fun build() {
        title("左滑删除"); add(SwipeRow(requireContext()), 50)
        title("拖动，松手贴边"); add(DragArea(requireContext()), 200)
        text("自己处理触摸要算：按下位置、移动距离、速度、多个手指、松手动画，一百多行。ViewDragHelper 都做好了，只要回答三个问题：谁能拖、拖到哪、松手去哪。DrawerLayout 就是用它写的。")
    }
}
