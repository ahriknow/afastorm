(() => {
    const addLanguageLink = () => {
        const toolbar = document.querySelector("#menu-bar .right-buttons");
        if (!toolbar) return false;

        const isChinese = window.location.pathname.includes("/zh/");
        const link = document.createElement("a");
        link.className = "icon-button language-switch";
        link.href = window.location.pathname.replace(
            isChinese ? "/zh/" : "/en/",
            isChinese ? "/en/" : "/zh/",
        );
        link.textContent = isChinese ? "EN" : "中文";
        link.title = isChinese ? "English" : "简体中文";
        link.setAttribute("aria-label", link.title);
        toolbar.prepend(link);
        return true;
    };

    if (!addLanguageLink()) {
        document.addEventListener("DOMContentLoaded", addLanguageLink, { once: true });
    }
})();
