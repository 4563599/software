package com.demo.cases

import android.view.LayoutInflater
import android.widget.FrameLayout
import android.widget.LinearLayout
import com.demo.*

/**
 * A26 inflate 的三个参数、XML 怎么变成 View
 * 场景：XML 里写了高 100dp，加进列表后却只有一点点高。
 */
class A26_Inflate : CasePage() {
    override fun build() {
        val inflater = LayoutInflater.from(context)
        val left = FrameLayout(requireContext()); val right = FrameLayout(requireContext())
        title("a26_card.xml 的最外层写着：宽 120dp，高 100dp")
        compare("inflate(id, null)", left, "inflate(id, parent, false)", right, 130)
        buttons("加载" to {
            left.removeAllViews(); right.removeAllViews()
            // ① 错：没有父布局，最外层写的宽高没人认识，全丢了
            val a = inflater.inflate(R.layout.a26_card, null)
            log("传 null：layoutParams = ${a.layoutParams}")
            left.addView(a)
            // ② 对：给它父布局，宽高才有效；false 表示先不加进去（关键）
            val b = inflater.inflate(R.layout.a26_card, right, false)
            log("传 parent, false：宽 ${Math.round(b.layoutParams.width / 1f.dp)}dp，高 ${Math.round(b.layoutParams.height / 1f.dp)}dp")
            right.addView(b)
        }, "传 parent, true 再 addView" to {
            // ③ true：已经加进去了，再加一次就报错
            try { val c = inflater.inflate(R.layout.a26_card, right, true); log("返回的是父布局自己：${c === right}"); right.addView(right.getChildAt(0)) }
            catch (e: IllegalStateException) { bad("已经加过了，再加就报错：${e.message?.take(60)}") }
        })

        title("merge 和 include")
        buttons("看层级" to {
            val box = LinearLayout(context)
            // ④ merge 必须给父布局，而且是 true
            inflater.inflate(R.layout.a26_merge, box, true)
            log("merge：两个文字直接放进父布局，子 View ${box.childCount} 个，没有多包一层")
            try { inflater.inflate(R.layout.a26_merge, null) } catch (e: android.view.InflateException) { bad("merge 传 null：${(e.cause ?: e).message?.take(70)}") }
        })

        title("XML 是怎么变成 View 的")
        buttons("自己动手做一遍" to {
            // ⑤ 自己做一遍：打包时已经变成二进制的 XML，这里一个个标签读
            val parser = resources.getLayout(R.layout.a26_card)
            var depth = 0
            while (true) {
                val event = parser.next()
                if (event == org.xmlpull.v1.XmlPullParser.END_DOCUMENT) break
                if (event == org.xmlpull.v1.XmlPullParser.START_TAG) {
                    val name = parser.name
                    val full = if ('.' in name) name else "android.widget.$name"
                    // 2. 关键：按名字反射找到两个参数的构造方法
                    val type = Class.forName(full).getConstructor(android.content.Context::class.java, android.util.AttributeSet::class.java)
                    // 3. 创建，属性都在 AttributeSet 里
                    val view = type.newInstance(context, android.util.Xml.asAttributeSet(parser))
                    log("${"  ".repeat(depth++)}<$name> → ${view.javaClass.simpleName}")
                } else if (event == org.xmlpull.v1.XmlPullParser.END_TAG) depth--
            }
            log("布局越大，读文件加反射就越久，所以复杂页面打开慢")
        })
    }
}
