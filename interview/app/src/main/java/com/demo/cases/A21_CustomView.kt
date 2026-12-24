package com.demo.cases

import android.content.Context
import android.graphics.*
import android.graphics.drawable.GradientDrawable
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import com.demo.*

/**
 * A21 自定义 View 和自定义 ViewGroup
 * 场景：充电圆环（自己画），和标签流式布局（自己摆）。
 */
class A21_CustomView : CasePage() {

    /** 自定义 View：测量自己 + 画自己。good=false 时故意少写两步，看会怎样 */
    class Ring(context: Context, private val good: Boolean) : View(context) {
        var percent = 60f
            set(value) { field = value.coerceIn(0f, 100f); invalidate() }          // 只是样子变，用 invalidate；大小变才用 requestLayout
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }      // 关键：画笔放外面，不要在 onDraw 里 new
        private val area = RectF()

        override fun onMeasure(widthSpec: Int, heightSpec: Int) {
            if (!good) { super.onMeasure(widthSpec, heightSpec); return }           // 坏：不处理 wrap_content，它就和 match_parent 一样大
            val want = 110.dp + paddingLeft + paddingRight
            setMeasuredDimension(resolveSize(want, widthSpec), resolveSize(want, heightSpec))       // 关键：写 wrap_content 时用自己想要的大小
        }

        override fun onDraw(canvas: Canvas) {
            val line = 12f.dp
            val pad = if (good) paddingLeft.toFloat() else 0f                       // 关键：padding 要自己减掉，系统不管
            val size = minOf(width, height).toFloat()
            area.set(pad + line / 2, pad + line / 2, size - pad - line / 2, size - pad - line / 2)
            paint.style = Paint.Style.STROKE; paint.strokeWidth = line
            paint.color = C.line; canvas.drawArc(area, 0f, 360f, false, paint)
            paint.color = if (good) C.green else C.red; canvas.drawArc(area, -90f, percent * 3.6f, false, paint)
            paint.style = Paint.Style.FILL; paint.textSize = 20f.dp; paint.textAlign = Paint.Align.CENTER; paint.color = C.text
            canvas.drawText("${percent.toInt()}%", area.centerX(), area.centerY() - (paint.ascent() + paint.descent()) / 2, paint)     // 文字竖直居中的写法
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {                     // 可以拖着改
            parent.requestDisallowInterceptTouchEvent(true)
            if (event.actionMasked == MotionEvent.ACTION_UP) performClick()
            percent = event.x / width * 100
            return true
        }
        override fun performClick(): Boolean = super.performClick()
    }

    override fun build() {
        val context = requireContext()
        fun frame(view: View) = LinearLayout(context).apply { background = GradientDrawable().apply { setColor(0xFFFEF3C7.toInt()) }; addView(view, LinearLayout.LayoutParams(WRAP, WRAP)) }
        val bad = Ring(context, false).apply { setPadding(12.dp, 12.dp, 12.dp, 12.dp); setBackgroundColor(0xFFFECACA.toInt()) }
        val good = Ring(context, true).apply { setPadding(12.dp, 12.dp, 12.dp, 12.dp); setBackgroundColor(0xFFBBF7D0.toInt()) }
        title("自定义 View：两个都写 wrap_content 和 12dp 的 padding")
        compare("少写两步", frame(bad), "写全了", frame(good), 170)
        text("左边占满了，padding 也没有用；右边大小正好。手指在圆环上左右拖，可以改数字。")
        main.postDelayed({ log("左边 ${bad.width}×${bad.height}，右边 ${good.width}×${good.height}") }, 300)

        title("自定义 ViewGroup：放不下就换行")
        val words = listOf("快充", "慢充", "免停车费", "有洗手间", "地下停车场", "24 小时", "空闲 3 个")
        val row = LinearLayout(context); val flow = FlowLayout(context, 6.dp)       // FlowLayout 的代码在 Ui.kt：onMeasure 算多高，onLayout 一个个摆
        for (box in listOf<ViewGroup>(row, flow)) for (word in words) box.addView(context.label(word, 12f, C.blue).apply { background = round(0xFFDBEAFE.toInt(), 12); setPadding(9.dp, 4.dp, 9.dp, 4.dp); maxLines = 1 })
        compare("LinearLayout", row, "自己写的 FlowLayout", flow, 130)
        text("顺序：测量 onMeasure（多大）→ 布局 onLayout（放哪）→ 画 onDraw（长什么样）。自定义 View 主要写第 1、3 步，自定义 ViewGroup 主要写第 1、2 步。")
    }
}
