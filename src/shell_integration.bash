# Integración de Orion con bash: las mismas marcas OSC 133 que shell_integration.zsh.
#
# Se carga con --rcfile, que reemplaza a ~/.bashrc y no admite -l: acá se hace lo que haría un
# bash de login (el PATH de Homebrew, cargo, etc. vive en el perfil).

[ -f /etc/profile ] && . /etc/profile
__orion_profile=0
for f in ~/.bash_profile ~/.bash_login ~/.profile; do
    if [ -f "$f" ]; then . "$f"; __orion_profile=1; break; fi
done
# Sin perfil, nadie cargó el .bashrc. (Con perfil, lo normal es que él lo cargue.)
[ "$__orion_profile" = 0 ] && [ -f ~/.bashrc ] && . ~/.bashrc

__orion_first=1
__orion_ran=0
__orion_at_prompt=0

__orion_precmd() {
    local code=$?
    if [ "$__orion_first" = 0 ]; then
        if [ "$__orion_ran" = 1 ]; then
            printf '\e]133;D;%d\a' "$code"
        else
            printf '\e]133;D\a'
        fi
    fi
    __orion_first=0
    __orion_ran=0
    local title=${PWD##*/}
    printf '\e]0;%s\a\e]9;9;%s\a\e]133;A\a' "${title:-$PWD}" "$PWD"
    return $code
}

# Va al final de PROMPT_COMMAND: agrega la marca B a lo que haya dejado el tema en PS1 y recién
# entonces deja que la trampa DEBUG cuente el próximo comando.
__orion_ready() {
    case $PS1 in
        *'133;B'*) ;;
        *) PS1="$PS1"'\[\e]133;B\a\]' ;;
    esac
    __orion_at_prompt=1
}

# DEBUG corre antes de cada comando; solo el primero tras el prompt es el que escribiste.
# ponytail: reemplaza una trampa DEBUG que ya tuvieras; para convivir haría falta bash-preexec.
__orion_preexec() {
    [ "$__orion_at_prompt" = 1 ] || return 0
    case $BASH_COMMAND in __orion_*) return 0 ;; esac
    __orion_at_prompt=0
    __orion_ran=1
    printf '\e]133;C\a'
}

PROMPT_COMMAND="__orion_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND};__orion_ready"
trap '__orion_preexec' DEBUG
