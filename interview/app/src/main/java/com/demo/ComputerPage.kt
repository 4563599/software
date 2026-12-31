package com.demo

import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import androidx.core.widget.NestedScrollView
import androidx.fragment.app.Fragment

/** 手机上运行不了的案例：说明原因，和在电脑上怎么运行。清单在 assets/computer.txt */
class ComputerPage : Fragment() {
    override fun onCreateView(inflater: LayoutInflater, container: ViewGroup?, saved: Bundle?): View {
        val context = requireContext()
        val case = Case.find(context, requireActivity().intent.getStringExtra("id"))!!
        val column = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; setPadding(16.dp, 12.dp, 16.dp, 16.dp) }
        fun add(view: View, top: Int) = column.addView(view, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = top.dp })
        add(context.label("看什么：" + case.see, 13f, C.soft).apply { background = round(Color.WHITE); setPadding(12.dp, 10.dp, 12.dp, 10.dp) }, 0)
        add(context.label("这个案例要在电脑上运行", 16f, C.text, true), 18)
        add(context.label(case.onlyComputer!!, 14f, C.text), 6)
        add(context.label("在电脑上怎么运行", 16f, C.text, true), 18)
        add(context.label("1. 打开电脑上放案例的文件夹，里面有一个 run.bat。\n2. 点一下窗口上面的地址栏，输入 powershell，按回车。\n3. 在打开的窗口里输入下面这一句，按回车。", 14f, C.text), 6)
        add(context.label(".\\run.bat ${case.id}", 15f, Color.parseColor("#E5E7EB")).apply { typeface = Typeface.MONOSPACE; background = round(Color.parseColor("#111827")); setPadding(14.dp, 12.dp, 14.dp, 12.dp) }, 8)
        add(context.label("几秒后，结果就打印在那个窗口里。讲解和完整代码在下面，手机上也能看。", 13f, C.soft), 8)
        column.addStudy(case)
        return NestedScrollView(context).apply { addView(column) }
    }
}
