package com.demo.cases

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.view.View
import com.demo.*

/**
 * A55 屏幕适配
 * 场景：设计图宽 360，上面有个按钮宽 180，正好一半。换到别的手机，还是一半吗？
 */
class A55_Screens : CasePage() {
    override val logHeight = 130
    class Phone(val name: String, val widthPx: Int, val density: Float) { val widthDp get() = widthPx / density }
    private val phones = listOf(Phone("小屏 720px", 720, 2f), Phone("常见 1080px", 1080, 2.75f), Phone("大屏 1440px", 1440, 3.5f), Phone("平板 1600px", 1600, 2f))

    /** 按比例画出每台手机的屏幕，和里面的按钮 */
    inner class Preview(context: Context) : View(context) {
        var width: (Phone) -> Float = { 180 * it.density }
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 11f.dp }
        override fun onDraw(canvas: Canvas) {
            phones.forEachIndexed { i, phone ->
                val top = (i * 46).dp.toFloat(); val screen = getWidth().toFloat()
                // 每台手机都画成一样宽，好比较比例
                val button = screen * width(phone) / phone.widthPx
                paint.color = Color.WHITE; canvas.drawRoundRect(0f, top + 16f.dp, screen, top + 40f.dp, 4f.dp, 4f.dp, paint)
                paint.color = if (Math.abs(button / screen - 0.5f) < 0.01f) C.green else C.red
                canvas.drawRoundRect(0f, top + 16f.dp, button, top + 40f.dp, 4f.dp, 4f.dp, paint)
                paint.color = C.soft; canvas.drawText("${phone.name}（宽 ${phone.widthDp.toInt()}dp）", 0f, top + 12f.dp, paint)
                paint.color = Color.WHITE; canvas.drawText("占 ${(button / screen * 100).toInt()}%", 6f.dp, top + 32f.dp, paint)
            }
            paint.color = C.text; canvas.drawRect(getWidth() / 2f, 0f, getWidth() / 2f + 1f.dp, height.toFloat(), paint)
        }
    }

    override fun build() {
        val preview = Preview(requireContext())
        text("中间的竖线是一半。绿色表示正好一半。")
        add(preview, 190)
        fun use(name: String, note: String, how: (Phone) -> Float) { preview.width = how; preview.invalidate(); log("$name：$note") }
        // ① 写像素：每台占的比例差得最多，不要用
        buttons("写 540px" to { use("写像素", "每台都是 540 个点，差得最多，绝对不要用") { 540f } },
            // ② 写 dp：大小差不多，但屏幕越宽占得越少
            "写 180dp" to { use("写 dp", "实际大小差不多，但屏幕越宽占得越少。平板上本来就该多放点东西，这不一定是坏事") { 180 * it.density } },
            // ③ 改 density：在 Activity 的 setContentView 之前改
            "改 density（今日头条方案）" to { use("改 density", "density = 屏幕宽 ÷ 360，每台手机都当成 360dp 宽，所以比例都一样") { 180 * (it.widthPx / 360f) } },
            // ④ 写百分比：直接按比例，最自然
            "ConstraintLayout 50%" to { use("写百分比", "layout_constraintWidth_percent=0.5，直接按比例，最自然") { it.widthPx * 0.5f } })
        val metrics = resources.displayMetrics
        log("这台手机：宽 ${metrics.widthPixels}px，density ${metrics.density}，也就是 ${(metrics.widthPixels / metrics.density).toInt()}dp")
        text("还有 smallestWidth 方案：values-sw360dp、values-sw411dp 各放一份 dimens，系统自己挑，稳定但文件多。\n平时：尺寸用 dp、文字用 sp、宽度用 0dp 或百分比、图标用矢量图，再处理刘海（案例 A29），多数手机就都没问题。平板用 layout-sw600dp 另做一套。")
    }
}
