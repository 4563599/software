package com.demo

import android.content.Context
import android.content.res.Resources
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.TextView
import kotlin.math.max

const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

object C {
    val blue = Color.parseColor("#2563EB"); val green = Color.parseColor("#15803D"); val red = Color.parseColor("#DC2626"); val orange = Color.parseColor("#D97706")
    val text = Color.parseColor("#1F2937"); val soft = Color.parseColor("#6B7280"); val line = Color.parseColor("#E5E7EB"); val page = Color.parseColor("#F3F4F6")
    val balls = intArrayOf(blue, green, orange, red, Color.parseColor("#7C3AED"), Color.parseColor("#0891B2"))
}

val Int.dp: Int get() = Math.round(this * Resources.getSystem().displayMetrics.density)
val Float.dp: Float get() = this * Resources.getSystem().displayMetrics.density

fun round(color: Int, radius: Int = 8, line: Int = 0) = GradientDrawable().apply {
    setColor(color)
    cornerRadius = radius.dp.toFloat()
    if (line != 0) setStroke(1.dp, line)
}

fun Context.label(text: CharSequence, size: Float = 14f, color: Int = C.text, bold: Boolean = false) = TextView(this).apply {
    this.text = text
    textSize = size
    setTextColor(color)
    if (bold) typeface = Typeface.DEFAULT_BOLD
    setLineSpacing(0f, 1.15f)
}

/** 有颜色的方块，案例里当作“一个 View” */
fun Context.box(text: String, color: Int) = label(text, 13f, Color.WHITE, true).apply {
    gravity = Gravity.CENTER
    background = round(color)
}

fun Context.button(text: String, color: Int = C.blue, action: (View) -> Unit) = label(text, 14f, Color.WHITE, true).apply {
    background = RippleDrawable(ColorStateList.valueOf(0x40FFFFFF), round(color), null)
    setPadding(14.dp, 9.dp, 14.dp, 9.dp)
    gravity = Gravity.CENTER
    setOnClickListener(action)
}

/** 自动换行的容器（案例 A21 讲它是怎么写的） */
class FlowLayout(context: Context, private val gap: Int = 8.dp) : ViewGroup(context) {
    override fun onMeasure(widthSpec: Int, heightSpec: Int) {
        val width = MeasureSpec.getSize(widthSpec)
        var x = 0; var y = 0; var row = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            measureChild(child, widthSpec, heightSpec)
            if (x > 0 && x + child.measuredWidth > width) { x = 0; y += row + gap; row = 0 }
            x += child.measuredWidth + gap
            row = max(row, child.measuredHeight)
        }
        setMeasuredDimension(width, resolveSize(y + row, heightSpec))
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        var x = 0; var y = 0; var row = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (x > 0 && x + child.measuredWidth > r - l) { x = 0; y += row + gap; row = 0 }
            child.layout(x, y, x + child.measuredWidth, y + child.measuredHeight)
            x += child.measuredWidth + gap
            row = max(row, child.measuredHeight)
        }
    }
}

/** 横条图：比大小、比快慢用 */
class Bars(context: Context) : View(context) {
    class Bar(val name: String, val value: Double, val text: String, val color: Int)
    private val bars = ArrayList<Bar>()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    fun clear() { bars.clear(); requestLayout(); invalidate() }

    /** 同名的会换成新的 */
    fun put(name: String, value: Double, text: String, color: Int = C.blue) {
        val bar = Bar(name, value, text, color)
        val old = bars.indexOfFirst { it.name == name }
        if (old < 0) bars += bar else bars[old] = bar
        requestLayout(); invalidate()
    }

    override fun onMeasure(widthSpec: Int, heightSpec: Int) = setMeasuredDimension(MeasureSpec.getSize(widthSpec), max(24, bars.size * 40).dp)

    override fun onDraw(canvas: Canvas) {
        paint.textSize = 12f.dp
        if (bars.isEmpty()) { paint.color = C.soft; canvas.drawText("点上面的按钮，结果会显示在这里", 0f, 16f.dp, paint); return }
        val most = max(bars.maxOf { it.value }, 1e-9)
        bars.forEachIndexed { i, bar ->
            val top = (i * 40).dp.toFloat()
            paint.color = C.text
            canvas.drawText(bar.name, 0f, top + 13f.dp, paint)
            canvas.drawText(bar.text, width - paint.measureText(bar.text), top + 13f.dp, paint)
            paint.color = C.line
            canvas.drawRoundRect(0f, top + 19f.dp, width.toFloat(), top + 29f.dp, 5f.dp, 5f.dp, paint)
            paint.color = bar.color
            canvas.drawRoundRect(0f, top + 19f.dp, max(6f.dp, (width * bar.value / most).toFloat()), top + 29f.dp, 5f.dp, 5f.dp, paint)
        }
    }
}
