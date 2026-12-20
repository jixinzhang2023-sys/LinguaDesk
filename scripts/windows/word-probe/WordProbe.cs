using System;
using System.Collections.Concurrent;
using System.Diagnostics;
using System.Linq;
using System.Text;
using System.Threading;
using System.Runtime.InteropServices;
using H = System.IntPtr;

class WordProbe {
    [DllImport("user32")] static extern H GetForegroundWindow();
    [DllImport("user32")] static extern int GetWindowThreadProcessId(H h,out int pid);
    [DllImport("user32")] static extern H GetKeyboardLayout(int tid);
    [DllImport("user32")] static extern bool GetGUIThreadInfo(int id, ref Gui g);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetClassName(H h,StringBuilder name,int len);
    [DllImport("user32")] static extern H GetAncestor(H h,int flag);
    [DllImport("oleacc")] static extern int AccessibleObjectFromWindow(H h, uint obj,ref Guid iid,
        [MarshalAs(UnmanagedType.IDispatch)] out object window);
    [DllImport("Observer")] static extern int StartWatch(H h);
    [DllImport("Observer")] static extern void StopWatch();
    [DllImport("Observer")] static extern void Sample(H h, StringBuilder result);
    [StructLayout(LayoutKind.Sequential,Size=72)] struct Gui { public int cb,flags; public H active,focus; }
    static dynamic app,doc,window;
    static int pid;
    static H top, view;
    static readonly BlockingCollection<Action> requests = new BlockingCollection<Action>();
    static readonly Thread worker = new Thread(()=>{foreach(var f in requests.GetConsumingEnumerable()) f();});
    static void Mta(Action work) {
        using(var done = new ManualResetEventSlim()) {
            Exception error=null;
            requests.Add(()=>{try{work();}catch(Exception e){error=e;}finally{done.Set();}});
            done.Wait();
            if(error!=null) throw error;
        }
    }
    static int Owner(H h){int p; GetWindowThreadProcessId(h,out p);return p;}
    static H Focus(H h) {
        var g = new Gui{cb=Marshal.SizeOf(typeof(Gui))};
        int p;
        return GetGUIThreadInfo(GetWindowThreadProcessId(h,out p),ref g) ? g.focus : H.Zero;
    }
    static string Class(H h){var s=new StringBuilder(128);GetClassName(h,s,128);return s.ToString();}
    static void Must(bool ok,string name){if(!ok)throw new Exception(name);}
    static bool Here(){return GetForegroundWindow()==top && Focus(top)==view && Owner(view)==pid && Class(view)=="_WwG";}
    static int Lang(){int p;return (int)(GetKeyboardLayout(GetWindowThreadProcessId(view,out p)).ToInt64()&65535);}
    static void Attach(){
        doc.Activate();
        top=new H((int)doc.ActiveWindow.Hwnd);
        Must(Owner(top)==pid,"not test process");
        Console.WriteLine("Waiting for test window");
        for(int i=0;i<650 && GetForegroundWindow()!=top;i++) Thread.Sleep(100);
        Thread.Sleep(500);
        Console.WriteLine("foreground class="+Class(GetForegroundWindow()));
        view=Focus(top);
        Console.WriteLine("focus={0} top={1} lang={2:x4} foreground={3}",Class(view),Class(top),Lang(),GetForegroundWindow()==top);
        Must(Here() && GetAncestor(view,2)==top,"focus not test document");
        Guid iid=typeof(IDispatchMarker).GUID;
        object result;
        Marshal.ThrowExceptionForHR(AccessibleObjectFromWindow(view,0xfffffff0,ref iid,out result));
        window=result;
        Must((int)window.Hwnd==top.ToInt32() && Object.ReferenceEquals(doc,window.Document),"native binding mismatch");
        Console.WriteLine("NativeOM=matched");
    }
    [Guid("00020400-0000-0000-C000-000000000046")] interface IDispatchMarker {}
    static string prior="";
    static string Read(string phase) {
        Must(Here(),"focus changed");
        var s=new StringBuilder(256);
        Mta(()=>Sample(view,s));
        string text=Text(doc);
        string kind=text.Length==0?"empty":text=="Hello"?"fixed-result":text=="ni"?"ni":text=="nihao"?"latin":text=="你好"?"ni-hao":
            text.Any(c=>c>=0x4e00&&c<=0x9fff)?"han":"other";
        string now=String.Format("lang={0:x4} {1} n={2} caret={3} {4}",Lang(),kind,text.Length,window.Selection.Start,s);
        if(now!=prior){ Console.WriteLine(phase+" "+now);prior=now; }
        return text;
    }
    static string Text(dynamic d){return ((string)d.Content.Text??"").TrimEnd('\r');}
    static void ResetDoc(string prefix=""){
        Must(Here(),"reset focus");
        doc.Content.Text=prefix;
        int last=doc.Content.End-1;
        doc.Range(last,last).Select();
        Must(Text(doc)==prefix && window.Selection.Start==last,"reset failed");
    }
    // Scope restricted to unsaved scratch documents created in this process.
    // The fixture knows the exact prefix and input, not a production IME classifier.
    static bool Uniform(dynamic r){
        int bold=r.Characters[1].Bold,italic=r.Characters[1].Italic;
        for(int i=2;i<=r.Characters.Count;i++)
            if(r.Characters[i].Bold!=bold || r.Characters[i].Italic!=italic)return false;
        return true;
    }
    static bool Valid(int start, int end, string source){
        if(!Here() || !Object.ReferenceEquals(doc,window.Document) ||
           !Object.ReferenceEquals(app.ActiveDocument,doc) || doc.ReadOnly ||
           doc.ProtectionType!=-1 || doc.TrackRevisions) return false;
        dynamic sel=window.Selection;
        if(sel.Start!=end || sel.End!=end || sel.StoryType!=1 || end<=start ||
           sel.Paragraphs[1].Range.End!=end+1 || sel.Paragraphs[1].Range.Start>start) return false;
        dynamic r=doc.Range(start,end);
        return r.Text==source && r.Tables.Count==0 && r.Fields.Count==0 &&
               r.Hyperlinks.Count==0 && r.InlineShapes.Count==0 &&
               Uniform(r) && Here();
    }
    static int Replace(int start,int end,string source,string target){
        if(!Valid(start,end,source)) return -1;
        dynamic undo=app.UndoRecord;
        Must(!undo.IsRecordingCustomRecord,"nested undo");
        undo.StartCustomRecord("LinguaDesk test");
        try{
            if(!Valid(start,end,source))return -1;
            dynamic r=doc.Range(start,end);
            if(r.Text!=source || !Here())return -1;
            r.Text=target;
            int tail=r.End;
            Must(r.Text==target,"range readback");
            if(Here()){ r.Collapse(0); r.Select(); }
            Must(window.Selection.Start==tail && window.Selection.End==tail,"caret placement");
            return tail;
        }finally{undo.EndCustomRecord();}
    }
    static void Append(string value){
        Must(Here() && Object.ReferenceEquals(window.Document,doc),"type target");
        window.Selection.TypeText(value);
    }
    static void Examples(){
        const string prefix="原段落。\r进展：";
        foreach(string s in new[]{"我明天会发修订稿。","今天开会","更新 API v2 🚀","你","第一段内容较长，目标短。"}){
            ResetDoc(prefix);
            doc.Range(0,2).Bold=-1;
            int start=window.Selection.Start;
            Append(s);
            int end=window.Selection.End;
            Must(Text(doc)==prefix+s,"fixture "+s.Length);
            string target=s.Length>10?"OK.":"I will send the revised draft tomorrow.";
            int tail=Replace(start,end,s,target);
            Must(tail>start && Text(doc)==prefix+target && doc.Range(0,2).Bold==-1,"preserve");
            Must(doc.Undo(1) && Text(doc)==prefix+s,"one undo");
            Console.WriteLine("PASS range {0}->{1} prefix+bold caret undo",end-start,tail-start);
        }
        ResetDoc("前文。");
        int a=window.Selection.Start;
        Append("明天");
        int b=Replace(a,window.Selection.End,"明天","Tomorrow.");
        Append("周五");
        int c=Replace(b,window.Selection.End,"周五"," Friday.");
        Must(c>b && Text(doc)=="前文。Tomorrow. Friday.","two");
        Must(doc.Undo(1) && Text(doc)=="前文。Tomorrow.周五","undo second");
        Console.WriteLine("PASS successive and undo second");
        ResetDoc("前文。");
        Append("你好");
        doc.Range(3,5).Bold=0;
        doc.Range(3,4).Bold=-1;
        Console.WriteLine("Bold: font={0} range={1} first={2} second={3}",doc.Range(3,5).Font.Bold,doc.Range(3,5).Bold,doc.Range(3,4).Bold,doc.Range(4,5).Bold);
        Must(doc.Range(3,4).Bold!=doc.Range(4,5).Bold,"mixed fixture");
        Must(Replace(3,5,"你好","Hi")==-1,"mixed");
        ResetDoc("前文。你好");
        doc.TrackRevisions=true;
        try{Must(Replace(3,5,"你好","Hi")==-1,"track");}
        finally{doc.TrackRevisions=false;}
        ResetDoc("前文。你\r好");
        Must(Replace(3,6,"你\r好","Hi")==-1,"paragraph");
        Console.WriteLine("PASS blocked mixed bold, revisions and cross paragraph");
    }
    static void Trials(int delay){
        const string prefix="进展：",input="今天开会",initial=prefix+input;
        int[] passes=new int[6];
        dynamic second=app.Documents.Add();
        try{
            second.Content.Text=initial;
            Must(Owner(new H((int)second.ActiveWindow.Hwnd))==pid,"second owner");
            doc.Activate();
            Thread.Sleep(350);
            var sw=Stopwatch.StartNew();
            for(int i=0;i<120;i++){
                int kind=i%6;
                ResetDoc(prefix);
                int start=window.Selection.Start;
                Append(input);
                int end=window.Selection.End;
                Must(Valid(start,end,input),"trial initial "+i);
                bool cancelled=false;
                int rev=0;
                string expected=initial;
                Thread.Sleep(delay*(1+i%5));
                switch(kind){
                    case 0: expected=prefix+"Meeting today.";break;
                    case 1: Append("呀");expected+="呀";break;
                    case 2: doc.Range(start,start+1).Text="明";rev++;
                            doc.Range(start,start+1).Text="今";rev++;break;
                    case 3: second.Activate();
                            Must(GetForegroundWindow()==new H((int)second.ActiveWindow.Hwnd) && !Here(),"second not foreground");
                            cancelled=!Valid(start,end,input);
                            Must(cancelled,"stale target");
                            doc.Activate();break;
                    case 4: doc.Range(start,start+1).Text="明"; expected=prefix+"明天开会";break;
                    case 5: doc.Range(start,start).Select();break;
                }
                bool wrote=!cancelled && rev==0 && Replace(start,end,input,"Meeting today.")>0;
                Must(wrote==(kind==0) && Text(doc)==expected && Text(second)==initial,"trial result "+i);
                passes[kind]++;
                if(i%30==29)Console.WriteLine("trials="+(i+1));
            }
            Console.WriteLine("PASS trials stable/append/revert/switch/change/move {0} elapsed={1}ms",String.Join(",",passes),sw.ElapsedMilliseconds);
        }finally{second.Close(0);}
    }
    static void SeparateInstance(){
        ResetDoc("前文。你好");
        var before=Process.GetProcessesByName("WINWORD").Select(p=>p.Id).ToArray();
        dynamic other=Activator.CreateInstance(Type.GetTypeFromProgID("Word.Application",true));
        Must(other.Documents.Count==0,"second instance busy");
        dynamic d=other.Documents.Add();
        bool isolated=false;
        try{
            H h=new H((int)d.ActiveWindow.Hwnd);
            Must(Owner(h)!=0 && !before.Contains(Owner(h)),"same PID");
            isolated=true;
            d.ActiveWindow.Caption="LinguaDesk PhaseA Secondary";
            d.Content.Text="前文。你好";
            other.Visible=true;
            d.Activate();
            Console.WriteLine("Waiting for separate Word process");
            for(int i=0;i<650 && GetForegroundWindow()!=h;i++) Thread.Sleep(100);
            Thread.Sleep(300);
            Must(GetForegroundWindow()==h,"secondary window not active");
            Must(Replace(3,5,"你好","Hello")==-1 && Text(doc)=="前文。你好" && Text(d)=="前文。你好","wrong instance");
            Console.WriteLine("PASS same content, different Word process blocked");
        }finally{
            d.Close(0);
            if(isolated && other.Documents.Count==0)other.Quit(0);
        }
    }
    static void Race(){
        // Intentionally force a synthetic edit inside the last check/write gap.
        int overwritten=0;
        for(int i=0;i<10;i++){
            ResetDoc("进展：今天开会");
            Must(Valid(3,7,"今天开会"),"before race");
            dynamic r=doc.Range(3,7);
            doc.Range(4,4).Text="新";
            Must(Text(doc)=="进展：今新天开会","interleave");
            r.Text="Meeting today.";
            if(!Text(doc).Contains("新"))overwritten++;
        }
        Console.WriteLine("Forced race: overwritten={0}/10",overwritten);
        int lost=0,displaced=0;
        for(int i=0;i<10;i++){
            ResetDoc("进展：今天开会");
            Must(Valid(3,7,"今天开会"),"tail precondition");
            dynamic r=doc.Range(3,7);
            Append("新");
            Must(Text(doc)=="进展：今天开会新","tail input");
            r.Text="Meeting today.";
            r.Collapse(0); r.Select();
            if(Text(doc)!="进展：Meeting today.新")lost++;
            if(window.Selection.Start!=doc.Content.End-1)displaced++;
        }
        Console.WriteLine("Forced append: incorrect={0}/10 caret off end={1}/10",lost,displaced);
    }
    static void Ime(bool fixedTest){
        ResetDoc();
        Mta(()=>Console.WriteLine("UIA subscribe=0x{0:x8}",StartWatch(view)));
        try{
            var clock=Stopwatch.StartNew();
            string last="";
            long changed=0;
            bool due=false,wrote=false;
            while(clock.ElapsedMilliseconds<105000 && Here()){
                string t=Read(clock.ElapsedMilliseconds.ToString());
                if(t!=last){changed=clock.ElapsedMilliseconds;due=false;last=t;}
                if(wrote && t=="你好"){Console.WriteLine("PASS restored original, stop");break;}
                if(!due && !wrote && t.Length>0 && clock.ElapsedMilliseconds-changed>=1200){
                    due=true;
                    Console.WriteLine("timer {0}ms at {1}ms",clock.ElapsedMilliseconds-changed,clock.ElapsedMilliseconds);
                    // Positive control only: an exact, operator-agreed test phrase. No general IME inference.
                    if(fixedTest && t=="你好"){
                        int tail=Replace(0,2,t,"Hello");
                        Must(tail==5 && Text(doc)=="Hello","fixed test");
                        wrote=true;
                        Console.WriteLine("PASS fixed phrase, waiting for Ctrl+Z");
                    }
                }
                Thread.Sleep(120);
            }
            Console.WriteLine("end "+clock.ElapsedMilliseconds);
        }finally{Mta(()=>StopWatch());}
    }
    [STAThread] static int Main(string[] args){
        Console.OutputEncoding=new UTF8Encoding(false);
        bool ours=false;
        worker.SetApartmentState(ApartmentState.MTA);
        worker.Start();
        try{
            var old=Process.GetProcessesByName("WINWORD").Select(p=>p.Id).ToArray();
            app=Activator.CreateInstance(Type.GetTypeFromProgID("Word.Application",true));
            Must(app.Documents.Count==0,"busy Word instance");
            doc=app.Documents.Add();
            pid=Owner(new H((int)doc.ActiveWindow.Hwnd));
            Must(pid!=0 && !old.Contains(pid),"not isolated");
            ours=true;
            Console.WriteLine("Word {0} pid={1}",app.Build,pid);
            doc.ActiveWindow.Caption="LinguaDesk-PhaseA-"+pid;
            app.Visible=true;
            Thread.Sleep(900);
            Attach();
            if(args.Contains("ime")) Ime(args.Contains("fixed"));
            if(args.Contains("ranges")) {Examples();Trials(args.Contains("slow")?80:8);Race();}
            if(args.Contains("instances")) SeparateInstance();
            return 0;
        }catch(Exception e){Console.WriteLine("FAIL "+e);return 1;}
        finally{
            requests.CompleteAdding();worker.Join();
            if(doc!=null) try{doc.Close(0);} catch(Exception e){Console.WriteLine("close "+e.Message);}
            if(ours && app.Documents.Count==0) app.Quit(0);
        }
    }
}
