package com.demo.cases

import android.animation.ObjectAnimator
import android.graphics.drawable.AnimationDrawable
import android.view.animation.TranslateAnimation
import android.widget.FrameLayout
import android.widget.ImageView
import com.demo.*

/**
 * A16 帧动画、补间动画、属性动画
 * 场景：按钮从左边移到右边，移完之后点它，没反应？
 */
class A16_Animations : CasePage() {
    override fun build() {
        val context = requireContext()
        fun lane(text: String, color: Int): Pair<FrameLayout, android.view.View> {
            val ball = context.box(text, color)
            // ① 点到了就会写出来
            ball.setOnClickListener { good("点到了“$text”，它的 left=${ball.left}，x=${ball.x.toInt()}") }
            return FrameLayout(context).apply { background = round(android.graphics.Color.WHITE); addView(ball, FrameLayout.LayoutParams(90.dp, 44.dp)); setOnClickListener { bad("点到了空白处") } } to ball
        }

        title("补间动画：只是画面移过去了")
        val (laneA, ballA) = lane("补间", C.red)
        add(laneA, 44)
        title("属性动画：真的移过去了")
        val (laneB, ballB) = lane("属性", C.green)
        add(laneB, 44)
        buttons("一起移到右边" to {
            val distance = (laneA.width - ballA.width).toFloat()
            // ② 补间动画：只是画面移过去，点击的位置还在原处
            ballA.startAnimation(TranslateAnimation(0f, distance, 0f, 0f).apply { duration = 600; fillAfter = true })
            // ③ 属性动画：真的改了属性，点击的位置跟着走（关键）
            ObjectAnimator.ofFloat(ballB, "translationX", distance).setDuration(600).start()
            log("移完之后，去右边点它们；再点左边原来的位置试试")
        }, "回到原处" to { ballA.clearAnimation(); ballB.translationX = 0f })

        title("帧动画：一张张图轮流放")
        val frames = AnimationDrawable().apply { for (color in C.balls) addFrame(round(color, 20), 150); isOneShot = false }
        add(ImageView(context).apply { setImageDrawable(frames) }, 40)
        // ④ 帧动画：几张图轮流放
        buttons("播放" to { frames.start() }, "停止" to { frames.stop() })
        text("图多又大时，帧动画会把所有图都放进内存，容易内存溢出。")
    }
}
