#include <windows.h>
#include <uiautomation.h>
#include <wrl.h>
#include <atomic>
#include <cstdio>
using namespace Microsoft::WRL;
using Handler = IUIAutomationTextEditTextChangedEventHandler;
class Events final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, Handler> {
public:
    std::atomic<int> composing{0}, finalised{0};
    HRESULT STDMETHODCALLTYPE HandleTextEditTextChangedEvent(
        IUIAutomationElement*, TextEditChangeType type, SAFEARRAY*) override {
        if (type == TextEditChangeType_Composition) ++composing;
        if (type == TextEditChangeType_CompositionFinalized) ++finalised;
        return S_OK;
    }
};
static ComPtr<IUIAutomation3> uia;
static ComPtr<IUIAutomationElement> root;
static ComPtr<Events> events, confirmed;
#define API extern "C" __declspec(dllexport)
API int StartWatch(HWND view) {
    HRESULT hr = CoCreateInstance(CLSID_CUIAutomation8, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_PPV_ARGS(&uia));
    if (FAILED(hr)) return hr;
    hr = uia->ElementFromHandle(view, &root);
    if (FAILED(hr) || !root) return E_FAIL;
    events = Make<Events>();
    hr = uia->AddTextEditTextChangedEventHandler(root.Get(), TreeScope_Subtree,
                  TextEditChangeType_Composition, nullptr, events.Get());
    if (FAILED(hr)) return hr;
    confirmed = Make<Events>();
    return uia->AddTextEditTextChangedEventHandler(root.Get(), TreeScope_Subtree,
                  TextEditChangeType_CompositionFinalized, nullptr, confirmed.Get());
}
API void StopWatch() {
    if (events) uia->RemoveTextEditTextChangedEventHandler(root.Get(), events.Get());
    if (confirmed) uia->RemoveTextEditTextChangedEventHandler(root.Get(), confirmed.Get());
    events.Reset(); confirmed.Reset(); root.Reset(); uia.Reset();
}
static int active(IUIAutomationElement* e) {
    ComPtr<IUIAutomationTextEditPattern> edit;
    if (!e) return -3;
    if (FAILED(e->GetCurrentPatternAs(UIA_TextEditPatternId,IID_PPV_ARGS(&edit)))) return -2;
    if (!edit) return -1;
    ComPtr<IUIAutomationTextRange> r;
    if (FAILED(edit->GetActiveComposition(&r))) return -4;
    return r ? 1 : 0;
}
// Called only on the dedicated MTA thread. No document text or event strings retained.
API void Sample(HWND view, char* result) {
    ComPtr<IUIAutomationElement> e;
    DWORD pid = 0;
    GetWindowThreadProcessId(view, &pid);
    int p = 0, control = 0;
    if (uia && SUCCEEDED(uia->GetFocusedElement(&e)) && e) {
        e->get_CurrentProcessId(&p);
        if (p == (int)pid) e->get_CurrentControlType(&control);
        else e.Reset();
    }
    BOOL hasEdit = FALSE;
    VARIANT v{};
    if (e && SUCCEEDED(e->GetCurrentPropertyValue(UIA_IsTextEditPatternAvailablePropertyId,&v)))
        hasEdit = v.vt == VT_BOOL && v.boolVal;
    VariantClear(&v);
    // Legacy WM_IME_CONTROL diagnostic only. Neither value proves IME commitment.
    constexpr WPARAM getOpen = 0x0005, getConversion = 0x0001;
    auto ime = ImmGetDefaultIMEWnd(view);
    DWORD_PTR open = 99, mode = 99;
    if (ime) {
        SendMessageTimeoutW(ime,WM_IME_CONTROL,getOpen,0,SMTO_ABORTIFHUNG,150,&open);
        SendMessageTimeoutW(ime,WM_IME_CONTROL,getConversion,0,SMTO_ABORTIFHUNG,150,&mode);
    }
    sprintf_s(result,256,"control=%d available=%d focus=%d root=%d composition=%d final=%d imm=%u/%u",
        control,hasEdit,active(e.Get()),active(root.Get()),events ? events->composing.load() : -1,
        confirmed ? confirmed->finalised.load() : -1,(unsigned)open,(unsigned)mode);
}
