package com.demo.cases

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.view.View
import com.demo.*

/**
 * A32 自己画文字怎么换行、getDimension 三兄弟
 * 场景：分享海报要自己画一段很长的介绍，结果文字冲出了右边。
 */
class A32_TextDrawing : CasePage() {
    private val words = "深圳湾充电站，24 小时营业，有 12 个 120kW 快充桩，停车免费两小时，旁边有便利店和洗手间。"

    inner class Poster(context: Context, private val good: Boolean) : View(context) {
        private val paint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 14f.dp; color = C.text }
        private var layout: StaticLayout? = null
        override fun onSizeChanged(w: Int, h: Int, oldW: Int, oldH: Int) {
            // 关键：告诉它最多多宽，它负责换行
            layout = StaticLayout.Builder.obtain(words, 0, words.length, paint, w - 16.dp)
                .setAlignment(Layout.Alignment.ALIGN_NORMAL).setLineSpacing(3f.dp, 1f).setMaxLines(5).setEllipsize(android.text.TextUtils.TruncateAt.END).build()
        }
        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(Color.WHITE)
            // 坏：drawText 只画一行
            // ① 错：drawText 只画一行，冲出去了
            if (!good) { canvas.drawText(words, 8f.dp, 24f.dp, paint); return }
            // ② 对：StaticLayout 会换行；没有 x、y 参数，要先移动画布（关键）
            canvas.save(); canvas.translate(8f.dp, 8f.dp); layout!!.draw(canvas); canvas.restore()
        }
    }

    override fun build() {
        title("画一段很长的文字")
        compare("drawText", Poster(requireContext(), false), "StaticLayout", Poster(requireContext(), true), 140)
        text("平时直接用 TextView，它里面就是 StaticLayout 或 DynamicLayout。自己画海报、弹幕、聊天气泡时才用。")

        title("getDimension 三兄弟：资源写的是 10.9dp")
        val r = resources
        val density = r.displayMetrics.density
        log("屏幕密度 $density，10.9dp = ${10.9f * density} 像素")
        // ③ 同一个 10.9dp，三个方法得到的不一样
        log("getDimension            → ${r.getDimension(R.dimen.a32_size)}   小数，不取整")
        log("getDimensionPixelOffset → ${r.getDimensionPixelOffset(R.dimen.a32_size)}   直接去掉小数，用来算位置")
        log("getDimensionPixelSize   → ${r.getDimensionPixelSize(R.dimen.a32_size)}   四舍五入，至少是 1，用来设大小")
        // ④ 很细的线：一个是 0，一个是 1
        log("0.1dp 的线：Offset → ${r.getDimensionPixelOffset(R.dimen.a32_line)}（看不见了），Size → ${r.getDimensionPixelSize(R.dimen.a32_line)}（还有 1 像素）")
        text("看下面的日志。做分割线、设宽高，用 getDimensionPixelSize。三个返回的都已经是像素，不要再乘密度。")
    }
}
