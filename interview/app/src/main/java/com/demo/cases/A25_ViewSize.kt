package com.demo.cases

import android.view.View
import android.view.ViewTreeObserver
import android.widget.LinearLayout
import com.demo.*

/**
 * A25 怎么拿到 View 的宽高、View.post 为什么可以
 * 场景：在 onCreate 里 getWidth()，永远是 0。
 */
class A25_ViewSize : CasePage() {
    override fun build() {
        val box = LinearLayout(requireContext())
        add(box, 60)
        buttons("新加一个 View，马上试各种办法" to {
            clearLog()
            box.removeAllViews()
            val view = requireContext().box("我", C.blue)

            // ① view.post：先存着，等加进窗口、量完再执行（关键）
            view.post { good("view.post：${size(view)}（加进界面之前就 post 了，也能等到）") }

            box.addView(view, LinearLayout.LayoutParams(120.dp, 50.dp))
            // ② 马上问：只是请求了布局，还没真的量，所以是 0
            bad("加完马上问：${size(view)}")

            // ③ 布局完了通知我
            view.viewTreeObserver.addOnGlobalLayoutListener(object : ViewTreeObserver.OnGlobalLayoutListener {
                // 用完要移除
                override fun onGlobalLayout() { view.viewTreeObserver.removeOnGlobalLayoutListener(this); good("OnGlobalLayoutListener：${size(view)}") }
            })
            // ④ 马上要画之前通知我
            view.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
                override fun onPreDraw(): Boolean { view.viewTreeObserver.removeOnPreDrawListener(this); good("OnPreDrawListener：${size(view)}（马上要画了）"); return true }
            })
            // ⑤ 自己量：只有 getMeasuredWidth，getWidth 还是 0
            view.measure(View.MeasureSpec.makeMeasureSpec(120.dp, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(50.dp, View.MeasureSpec.EXACTLY))
            good("自己 measure 之后：getMeasuredWidth=${view.measuredWidth}，但 getWidth 还是 ${view.width}")
            log("---- 这个方法结束，下面是系统布局之后 ----")
        })

        title("post 到底做了什么")
        buttons("比较三种 post" to {
            clearLog()
            box.removeAllViews()
            val view = requireContext().box("我", C.green)
            box.addView(view, LinearLayout.LayoutParams(120.dp, 50.dp))
            // ⑥ handler.post：马上去排队，不等布局
            main.post { log("handler.post：${size(view)}（赶不赶得上布局，看运气）") }
            view.post { good("view.post：${size(view)}") }
            // ⑦ 没加进界面的：一直不会执行
            View(context).post { bad("没加进界面的 View.post：不应该执行") }
            main.postDelayed({ log("没加进界面的 View，它的 post 一直没执行。它只是存着，等加进窗口才拿出来做") }, 500)
        })
        text("getMeasuredWidth 是量完就有，getWidth 是摆完才有。平时两个一样大。\n\nKotlin 里可以直接写 view.doOnLayout { }、doOnPreDraw { }。")
    }

    private fun size(view: View) = "${view.width}×${view.height}"
}
